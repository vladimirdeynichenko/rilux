#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[macro_use]
mod i18n;

mod capture;
mod crop;
mod edit;
mod export;
mod exportui;
mod icon_pixels;
mod layout;
#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
mod loader;
#[cfg(target_os = "macos")]
mod macos;
mod meta;
mod picks;
#[cfg(any(not(windows), test))]
mod pdf;
mod pool;
#[cfg(windows)]
mod print;
mod printui;
#[cfg(windows)]
mod sysutil;
mod theme;
mod ui;
mod update;
mod updateui;
mod view;
#[cfg(windows)]
mod wic;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{mpsc, Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, vec2, ColorImage, Id, Key, Modifiers, PointerButton, Pos2, Rect, TextureFilter,
    TextureHandle, TextureOptions, TextureWrapMode, Vec2, ViewportCommand,
};
use edit::Xf;
use loader::SortKey;
use pool::Pool;
use theme::Palette;

const APP_NAME: &str = "Rilux";
/// Длительность перехода между изображениями, с.
const TRANSITION: f32 = 0.34;
/// Плавное растворение в слайд-шоу, с.
const SLIDE_TRANSITION: f32 = 0.9;
/// Через сколько секунд бездействия прячется интерфейс.
const IDLE_HIDE: f32 = 2.4;
const MIN_ZOOM: f32 = 0.01;
const MAX_ZOOM: f32 = 40.0;
const ZOOM_STEP: f32 = 1.25;
/// Сколько секунд удаление можно отменить, прежде чем файл уйдёт в корзину.
const UNDO_WINDOW: f32 = 8.0;
const THUMB_SIDE: u32 = 192;
pub const SLIDE_INTERVALS: [f32; 6] = [2.0, 3.0, 5.0, 8.0, 10.0, 15.0];

fn settings_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    return std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(APP_NAME));
    #[cfg(target_os = "macos")]
    return std::env::var_os("HOME").map(|d| PathBuf::from(d).join("Library/Application Support").join(APP_NAME));
    #[cfg(not(any(windows, target_os = "macos")))]
    return std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .map(|d| d.join(APP_NAME));
}

/// Программа раньше называлась Viewer: переносим её настройки один раз.
#[cfg(windows)]
fn migrate_settings() {
    let (Some(new), Some(appdata)) = (settings_dir(), std::env::var_os("APPDATA")) else { return };
    let old = PathBuf::from(appdata).join("Viewer");
    if new.exists() || !old.join("settings.ron").exists() {
        return;
    }
    if std::fs::create_dir_all(&new).is_ok() {
        for name in ["settings.ron", "multi-window"] {
            let _ = std::fs::copy(old.join(name), new.join(name));
        }
    }
}

/// В Корзину (на Windows — с возможностью «Восстановить»).
fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    #[cfg(windows)]
    return sysutil::recycle(paths).map_err(|e| e.to_string());
    #[cfg(target_os = "macos")]
    return macos::recycle(paths);
    #[cfg(not(any(windows, target_os = "macos")))]
    return trash::delete_all(paths).map_err(|e| e.to_string());
}

/// Флаг «открывать каждый файл в новом окне» хранится отдельным файлом:
/// его нужно прочитать до создания окна.
fn multi_window_flag() -> Option<PathBuf> {
    settings_dir().map(|d| d.join("multi-window"))
}

fn icon_png(n: u32) -> std::io::Result<Vec<u8>> {
    let img = image::RgbaImage::from_raw(n, n, icon_pixels::render(n as usize)).expect("размер значка");
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(std::io::Error::other)?;
    Ok(png)
}

/// Значок PNG — для пакета Linux.
fn write_png(path: &Path, n: u32) -> std::io::Result<()> {
    std::fs::write(path, icon_png(n)?)
}

/// Значок в формате ICNS (PNG-кадры) — нужен сборке `.app` для macOS.
fn write_icns(path: &Path) -> std::io::Result<()> {
    let mut body = Vec::new();
    for (kind, n) in [(b"ic07", 128u32), (b"ic08", 256), (b"ic09", 512), (b"ic10", 1024), (b"ic11", 32), (b"ic12", 64)] {
        let png = icon_png(n)?;
        body.extend_from_slice(kind);
        body.extend_from_slice(&((png.len() + 8) as u32).to_be_bytes());
        body.extend_from_slice(&png);
    }
    let mut out = b"icns".to_vec();
    out.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    out.extend_from_slice(&body);
    std::fs::write(path, out)
}

fn main() -> eframe::Result<()> {
    // Служебный режим для скриптов сборки: rilux --write-icon <файл.icns | файл.png>.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "--write-icon") {
        if let Some(out) = args.get(2).map(Path::new) {
            let res = if out.extension().is_some_and(|e| e == "icns") { write_icns(out) } else { write_png(out, 256) };
            if let Err(e) = res {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if args.get(1).is_some_and(|a| a == "--version") {
        println!("Rilux {}", update::NOW);
        return Ok(());
    }
    i18n::set("");
    if args.get(1).is_some_and(|a| a == "--update") {
        if let Err(e) = update::console() {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    #[cfg(windows)]
    migrate_settings();
    // Старые macOS добавляют аргумент -psn_… при запуске из Finder.
    let initial = std::env::args_os()
        .skip(1)
        .find(|a| !a.to_string_lossy().starts_with("-psn"))
        .map(PathBuf::from);
    let ctx_slot: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
    let (inst_tx, inst_rx) = mpsc::channel::<String>();

    #[cfg(windows)]
    {
        let single = !multi_window_flag().is_some_and(|p| p.exists());
        if single {
            if !sysutil::acquire_instance()
                && sysutil::send_with_retry(initial.as_deref(), Duration::from_secs(4))
            {
                return Ok(());
            }
            sysutil::serve_instance(ctx_slot.clone(), inst_tx);
        }
    }
    // В macOS один экземпляр обеспечивает сама система, а файлы из Finder
    // приходят событием «открыть документ».
    #[cfg(target_os = "macos")]
    macos::install_open_handler(ctx_slot.clone(), inst_tx);
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let single = !multi_window_flag().is_some_and(|p| p.exists());
        if single {
            if linux::send_to_running(initial.as_deref()) {
                return Ok(());
            }
            linux::serve_instance(ctx_slot.clone(), inst_tx);
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(APP_NAME)
            // Wayland и X11 связывают окно с rilux.desktop (значок в доке, группировка).
            .with_app_id("rilux")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([640.0, 420.0])
            .with_drag_and_drop(true)
            .with_icon(theme::app_icon()),
        // Геометрию окна не восстанавливаем: при смене мониторов или масштаба
        // eframe мог открыть окно за пределами экрана.
        persist_window: false,
        centered: true,
        persistence_path: settings_dir().map(|d| d.join("settings.ron")),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| {
            let _ = ctx_slot.set(cc.egui_ctx.clone());
            Ok(Box::new(App::new(cc, initial, inst_rx)))
        }),
    )
}

// ───────────────────────────── данные ─────────────────────────────

pub struct Entry {
    pub frames: Vec<(TextureHandle, f32)>,
    pub orig: Vec2,
    pub format: String,
    pub file_size: u64,
    pub modified: Option<SystemTime>,
    pub has_alpha: bool,
    pub total: f32,
    pub hist: loader::Histogram,
    pub meta: meta::Meta,
}

impl Entry {
    /// Текстура для момента `t` анимации и время до следующего кадра.
    pub fn texture_at(&self, t: f32) -> (&TextureHandle, Option<f32>) {
        if self.frames.len() < 2 || self.total <= 0.0 {
            return (&self.frames[0].0, None);
        }
        let mut t = t % self.total;
        for (tex, d) in &self.frames {
            if t < *d {
                return (tex, Some(d - t));
            }
            t -= d;
        }
        (&self.frames[0].0, Some(0.01))
    }
}

pub type Content = Result<Rc<Entry>, String>;

#[derive(Clone)]
pub struct Shown {
    pub path: PathBuf,
    pub content: Content,
    pub since: Instant,
}

#[derive(Clone, Copy)]
pub struct View {
    pub zoom: f32,
    pub offset: Vec2,
    pub angle: f32,
    pub sx: f32,
    pub sy: f32,
}

#[derive(Clone)]
struct Pending {
    path: PathBuf,
    dir: f32,
    since: Instant,
    reload: bool,
}

pub struct Slideshow {
    pub paused: bool,
    pub was_fullscreen: bool,
    /// Момент, с которого отсчитывается интервал текущего снимка.
    pub shown_at: Instant,
}

pub struct PendingDelete {
    pub path: PathBuf,
    pub at: Instant,
    pub marked: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Open,
    Next,
    Prev,
    First,
    Last,
    GoTo(usize),
    ZoomIn,
    ZoomOut,
    Fit,
    Actual,
    RotCw,
    RotCcw,
    FlipH,
    FlipV,
    Save,
    Print,
    Theme,
    Fullscreen,
    Escape,
    Reveal,
    CopyPath,
    CopyImage,
    Crop,
    CropSave,
    SaveAs,
    ExportSave,
    Mark,
    OnlyMarked,
    MarksCopy,
    MarksMove,
    MarksDelete,
    MarksClear,
    MoveTo,
    MoveToOther,
    CopyTo,
    CopyToOther,
    Rename,
    ConfirmRename,
    Delete,
    ConfirmDelete,
    Undo,
    UndoDelete,
    Info,
    Strip,
    Compare,
    Slideshow,
    SlidePause,
    Checker,
    Pixel,
    Sort(SortKey),
    SortReverse,
    Update,
}

pub enum Msg {
    Toast(String),
    PrintDone(Option<String>),
    Saved(PathBuf, Result<(), String>),
    Fs(Vec<PathBuf>),
    /// Файл обрезан: прежнее содержимое — для отмены.
    Cropped(PathBuf, Result<Vec<u8>, String>),
    Weight(PathBuf, export::Params, Result<u64, String>),
    Exported(PathBuf, Result<u64, String>),
    Transferred(picks::Transfer, Vec<(PathBuf, PathBuf)>, Vec<String>),
}

// ───────────────────────────── приложение ─────────────────────────────

pub struct App {
    loader: Pool<Result<loader::Decoded, String>>,
    thumb_pool: Pool<Option<ColorImage>>,
    cache: HashMap<PathBuf, Content>,
    pub thumbs: HashMap<PathBuf, Option<TextureHandle>>,
    pub thumb_want: Vec<PathBuf>,
    thumb_requested: Vec<PathBuf>,
    pub files: Vec<PathBuf>,
    pub index: usize,
    pending: Option<Pending>,
    pub current: Option<Shown>,
    pub prev: Option<(Shown, View)>,
    pub trans_start: Instant,
    pub trans_dir: f32,
    pub trans_dur: f32,
    pub trans_fade: bool,

    pub zoom: f32,
    pub target_zoom: f32,
    pub offset: Vec2,
    pub target_offset: Vec2,
    pub fit: bool,
    pub xf: Xf,
    pub angle: f32,
    pub sx: f32,
    pub sy: f32,
    pub dragging: bool,

    // настройки
    pub dark: bool,
    /// Язык интерфейса: «ru», «en» или пусто — как в системе.
    pub lang: String,
    pub opacity: f32,
    applied_opacity: f32,
    pub checker: bool,
    pub pixel: bool,
    pub sort: SortKey,
    pub sort_rev: bool,
    pub slide_interval: f32,
    pub confirm_delete: bool,
    pub single_window: bool,
    pub show_strip: bool,
    pub show_info: bool,
    /// Раз в день узнавать, нет ли новой версии.
    pub updates: bool,

    // режимы
    pub compare: Option<(Shown, Xf)>,
    pub slideshow: Option<Slideshow>,
    pub pending_deletes: Vec<PendingDelete>,
    /// Файлы, удаление которых ждёт подтверждения.
    pub confirm: Option<Vec<PathBuf>>,
    pub crop: Option<crop::CropUi>,
    pub export: Option<exportui::ExportUi>,
    pub rename: Option<picks::RenameUi>,
    pub update: Option<update::Updater>,
    /// Версия, о которой сообщает плашка.
    pub update_news: Option<String>,
    /// Фоновая проверка получила ответ.
    pub update_done: Arc<std::sync::atomic::AtomicBool>,
    pub undo_ops: Vec<picks::UndoOp>,
    /// Потоки, запись которых надо дождаться при выходе.
    pub jobs: Vec<std::thread::JoinHandle<()>>,

    // отбор
    pub marks: HashSet<PathBuf>,
    pub only_marked: bool,
    pub keep_shown: Option<PathBuf>,
    pub dest_dir: Option<PathBuf>,
    pub marks_rect: Rect,
    pub export_params: export::Params,

    pub dont_ask: bool,
    pub print_ui: Option<printui::PrintUi>,
    pub capture: Option<capture::Capture>,
    pub print_opts: layout::Opts,

    pub strip_scroll: f32,
    pub strip_target: f32,
    pub strip_seen: Option<usize>,

    watcher: Option<notify::RecommendedWatcher>,
    watched_dir: Option<PathBuf>,
    fs_dirty: Option<Instant>,
    fs_paths: HashSet<PathBuf>,
    inst_rx: mpsc::Receiver<String>,

    pub has_icons: bool,
    pub ppp: f32,
    pub fullscreen: bool,
    maximized: bool,
    hwnd: isize,
    /// Область изображения (без панели сведений; в режиме сравнения — правая половина).
    pub canvas: Rect,
    /// Вся область под изображения (обе половины в режиме сравнения).
    pub area: Rect,
    pub toolbar_rect: Rect,
    pub strip_rect: Rect,
    pub last_activity: Instant,
    pub toast: Option<(String, Instant)>,
    pub zoom_toast: Option<Instant>,
    pub actions: Vec<Action>,
    pub msg_tx: mpsc::Sender<Msg>,
    msg_rx: mpsc::Receiver<Msg>,
    pub busy: bool,
    initial: Option<PathBuf>,
    title: String,
}

fn get<T>(cc: &eframe::CreationContext<'_>, key: &str, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
    cc.storage.and_then(|s| s.get_string(key)).and_then(|v| parse(&v))
}

fn parse_bool(v: &str) -> Option<bool> {
    v.parse().ok()
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, initial: Option<PathBuf>, inst_rx: mpsc::Receiver<String>) -> Self {
        let ctx = &cc.egui_ctx;
        // RILUX_VECTOR_ICONS — рисованные значки вместо Segoe (для проверки вида macOS/Linux).
        let has_icons = theme::setup_fonts(ctx) && std::env::var_os("RILUX_VECTOR_ICONS").is_none();
        theme::install(ctx);
        let lang = get(cc, "lang", |v| Some(v.to_string())).unwrap_or_default();
        i18n::set(&lang);
        let dark = get(cc, "dark_mode", parse_bool).unwrap_or_else(theme::system_is_dark);
        theme::set_dark(ctx, dark);
        let maximized = get(cc, "maximized", parse_bool).unwrap_or(false);
        if maximized {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
        }
        let workers = std::thread::available_parallelism().map(|n| n.get().clamp(1, 3)).unwrap_or(2);
        let (msg_tx, msg_rx) = mpsc::channel();
        let now = Instant::now();
        let updates = get(cc, "updates", parse_bool).unwrap_or(true);
        let update_done = Arc::new(std::sync::atomic::AtomicBool::new(true));
        if updates {
            let (done, ctx) = (update_done.clone(), ctx.clone());
            update::check_daily(move || {
                done.store(true, std::sync::atomic::Ordering::Relaxed);
                ctx.request_repaint();
            });
        }
        Self {
            loader: Pool::new(ctx, "decoder", workers, loader::load_job),
            thumb_pool: Pool::new(ctx, "thumbs", 2, loader::thumb_job),
            cache: HashMap::new(),
            thumbs: HashMap::new(),
            thumb_want: Vec::new(),
            thumb_requested: Vec::new(),
            files: Vec::new(),
            index: 0,
            pending: None,
            current: None,
            prev: None,
            trans_start: now,
            trans_dir: 0.0,
            trans_dur: TRANSITION,
            trans_fade: false,
            zoom: 1.0,
            target_zoom: 1.0,
            offset: Vec2::ZERO,
            target_offset: Vec2::ZERO,
            fit: true,
            xf: Xf::default(),
            angle: 0.0,
            sx: 1.0,
            sy: 1.0,
            dragging: false,
            dark,
            lang,
            opacity: get(cc, "opacity", |v| v.parse::<f32>().ok()).unwrap_or(1.0).clamp(0.2, 1.0),
            applied_opacity: 1.0,
            checker: get(cc, "checker", parse_bool).unwrap_or(true),
            pixel: get(cc, "pixel", parse_bool).unwrap_or(false),
            sort: get(cc, "sort", |v| Some(SortKey::parse(v))).unwrap_or(SortKey::Name),
            sort_rev: get(cc, "sort_rev", parse_bool).unwrap_or(false),
            slide_interval: get(cc, "slide_interval", |v| v.parse::<f32>().ok()).unwrap_or(5.0).clamp(1.0, 60.0),
            confirm_delete: get(cc, "confirm_delete", parse_bool).unwrap_or(true),
            single_window: !multi_window_flag().is_some_and(|p| p.exists()),
            show_strip: get(cc, "strip", parse_bool).unwrap_or(true),
            show_info: get(cc, "info", parse_bool).unwrap_or(false),
            updates,
            compare: None,
            slideshow: None,
            pending_deletes: Vec::new(),
            confirm: None,
            crop: None,
            export: None,
            rename: None,
            update: None,
            update_news: None,
            update_done,
            undo_ops: Vec::new(),
            jobs: Vec::new(),
            marks: get(cc, "marks", |v| Some(v.lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect())).unwrap_or_default(),
            only_marked: false,
            keep_shown: None,
            dest_dir: get(cc, "dest_dir", |v| (!v.is_empty()).then(|| PathBuf::from(v))),
            marks_rect: Rect::NOTHING,
            export_params: export::Params {
                format: get(cc, "export_format", export::Format::parse).unwrap_or(export::Format::Jpeg),
                quality: get(cc, "export_quality", |v| v.parse().ok()).unwrap_or(82).clamp(30, 100),
                size: [0, 0],
                keep_meta: get(cc, "export_meta", parse_bool).unwrap_or(true),
            },
            dont_ask: false,
            print_ui: None,
            print_opts: layout::Opts::default(),
            capture: capture::Capture::from_env(),
            strip_scroll: 0.0,
            strip_target: 0.0,
            strip_seen: None,
            watcher: None,
            watched_dir: None,
            fs_dirty: None,
            fs_paths: HashSet::new(),
            inst_rx,
            has_icons,
            ppp: 1.0,
            fullscreen: false,
            maximized,
            hwnd: 0,
            canvas: Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 760.0)),
            area: Rect::from_min_size(Pos2::ZERO, vec2(1180.0, 760.0)),
            toolbar_rect: Rect::NOTHING,
            strip_rect: Rect::NOTHING,
            last_activity: now,
            toast: None,
            zoom_toast: None,
            actions: Vec::new(),
            msg_tx,
            msg_rx,
            busy: false,
            initial,
            title: String::new(),
        }
    }

    pub fn entry(&self) -> Option<&Rc<Entry>> {
        self.current.as_ref().and_then(|s| s.content.as_ref().ok())
    }

    pub fn show_toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    pub fn modal_open(&self) -> bool {
        self.confirm.is_some() || self.print_ui.is_some() || self.export.is_some() || self.rename.is_some() || self.update.is_some()
    }

    // ───────────── список файлов ─────────────

    fn listing(&self, dir: &Path) -> Vec<PathBuf> {
        let mut v = loader::list_dir(dir);
        v.retain(|f| !self.pending_deletes.iter().any(|d| d.path == f.path));
        if self.only_marked {
            v.retain(|f| self.marks.contains(&f.path) || self.keep_shown.as_ref() == Some(&f.path));
        }
        loader::sort_files(&mut v, self.sort, self.sort_rev);
        v.into_iter().map(|f| f.path).collect()
    }

    fn current_path(&self) -> Option<PathBuf> {
        self.pending
            .as_ref()
            .map(|p| p.path.clone())
            .or_else(|| self.current.as_ref().map(|c| c.path.clone()))
    }

    fn open_path(&mut self, ctx: &egui::Context, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        self.only_marked = false;
        self.crop = None;
        self.export = None;
        self.rename = None;
        if path.is_dir() {
            let files = self.listing(&path);
            if files.is_empty() {
                self.show_toast(t!("В папке нет изображений", "No images in this folder"));
                return;
            }
            self.files = files;
            self.watch(ctx, &path);
            self.go_to(ctx, 0, 0.0);
            return;
        }
        let dir = path.parent().map(Path::to_path_buf);
        let mut files = dir.as_deref().map(|d| self.listing(d)).unwrap_or_default();
        if !files.contains(&path) {
            files.push(path.clone());
        }
        let idx = files.iter().position(|p| p == &path).unwrap_or(0);
        self.files = files;
        if let Some(d) = dir {
            self.watch(ctx, &d);
        }
        self.go_to(ctx, idx, 0.0);
    }

    fn watch(&mut self, ctx: &egui::Context, dir: &Path) {
        if self.watched_dir.as_deref() == Some(dir) {
            return;
        }
        use notify::Watcher;
        self.watcher = None;
        let tx = self.msg_tx.clone();
        let ctx = ctx.clone();
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res {
                if matches!(ev.kind, notify::EventKind::Access(_)) {
                    return;
                }
                let _ = tx.send(Msg::Fs(ev.paths));
                ctx.request_repaint();
            }
        });
        if let Ok(mut w) = w {
            if w.watch(dir, notify::RecursiveMode::NonRecursive).is_ok() {
                self.watcher = Some(w);
            }
        }
        self.watched_dir = Some(dir.to_path_buf());
        self.purge_marks(dir);
    }

    /// Забывает отметки файлов, которых в папке больше нет.
    fn purge_marks(&mut self, dir: &Path) {
        if self.marks.iter().any(|p| p.parent() == Some(dir)) {
            let there: HashSet<PathBuf> = loader::list_dir(dir).into_iter().map(|f| f.path).collect();
            // Пустой ответ — скорее отключённый диск, чем пустая папка.
            if !there.is_empty() {
                self.marks.retain(|p| p.parent() != Some(dir) || there.contains(p));
            }
        }
    }

    /// Перечитывает папку после изменений на диске (с задержкой-«антидребезгом»).
    fn refresh_dir(&mut self, ctx: &egui::Context) {
        self.fs_dirty = None;
        let changed: Vec<PathBuf> = self.fs_paths.drain().collect();
        let Some(dir) = self.watched_dir.clone() else { return };
        let cur = self.current_path();
        for p in &changed {
            self.cache.remove(p);
            self.thumbs.remove(p);
        }
        self.purge_marks(&dir);
        if self.only_marked && self.marked_here().is_empty() {
            self.only_marked = false;
        }
        let mut files = self.listing(&dir);
        if let Some(cur) = &cur {
            if !files.contains(cur) && cur.exists() && cur.parent() != Some(dir.as_path()) {
                files.push(cur.clone());
            }
        }
        let old_index = self.index;
        self.files = files;
        match cur {
            Some(cur) => {
                if let Some(i) = self.files.iter().position(|p| p == &cur) {
                    self.index = i;
                    if changed.contains(&cur) {
                        self.reload(ctx, cur);
                    } else {
                        self.schedule(ctx);
                    }
                } else if self.files.is_empty() {
                    self.current = None;
                    self.pending = None;
                    self.prev = None;
                } else {
                    // Текущий файл удалён или переименован где-то ещё.
                    self.go_to(ctx, old_index.min(self.files.len() - 1), 1.0);
                }
            }
            None => {}
        }
    }

    pub fn go_to(&mut self, ctx: &egui::Context, idx: usize, dir: f32) {
        if self.files.is_empty() {
            return;
        }
        let idx = idx.min(self.files.len() - 1);
        self.index = idx;
        self.pending = Some(Pending { path: self.files[idx].clone(), dir, since: Instant::now(), reload: false });
        self.schedule(ctx);
    }

    fn step(&mut self, ctx: &egui::Context, delta: i32) {
        let n = self.files.len() as i32;
        if n < 2 {
            return;
        }
        let i = (self.index as i32 + delta).rem_euclid(n) as usize;
        self.go_to(ctx, i, delta.signum() as f32);
    }

    fn reload(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.cache.remove(&path);
        self.thumbs.remove(&path);
        let is_current = self.current.as_ref().is_some_and(|c| c.path == path);
        let pending_other = self.pending.as_ref().is_some_and(|p| p.path != path);
        if is_current && !pending_other {
            self.pending = Some(Pending { path, dir: 0.0, since: Instant::now(), reload: true });
        }
        self.schedule(ctx);
    }

    /// Ставит в очередь текущий файл и соседей, освобождает лишнее.
    fn schedule(&mut self, ctx: &egui::Context) {
        let n = self.files.len();
        let i = self.index.min(n.saturating_sub(1));
        let mut order = Vec::new();
        if let Some(p) = &self.pending {
            order.push(p.path.clone());
        }
        if n > 0 {
            order.push(self.files[i].clone());
            if n > 1 {
                order.push(self.files[(i + 1) % n].clone());
                order.push(self.files[(i + n - 1) % n].clone());
            }
            if n > 3 {
                order.push(self.files[(i + 2) % n].clone());
            }
        }
        let mut seen = HashSet::new();
        let wanted: Vec<PathBuf> = order.into_iter().filter(|p| seen.insert(p.clone())).collect();
        let to_load = wanted.iter().filter(|p| !self.cache.contains_key(*p)).cloned().collect();
        let max_side = ctx.input(|i| i.max_texture_side).clamp(2048, 8192) as u32;
        self.loader.request(to_load, max_side);
        self.cache.retain(|p, _| seen.contains(p));
    }

    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok((path, r)) = self.loader.rx.try_recv() {
            let content = r.map(|d| Rc::new(make_entry(ctx, &path, d, self.pixel)));
            self.cache.insert(path, content);
        }
        while let Ok((path, img)) = self.thumb_pool.rx.try_recv() {
            let tex = img.map(|img| {
                let name = format!("thumb:{}", path.display());
                ctx.load_texture(name, img, tex_options(false))
            });
            self.thumbs.insert(path, tex);
        }
        while let Ok(s) = self.inst_rx.try_recv() {
            let s = s.trim().to_string();
            if !s.is_empty() {
                self.stop_slideshow(ctx);
                self.open_path(ctx, PathBuf::from(s));
            }
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
            #[cfg(windows)]
            sysutil::focus_window(self.hwnd);
        }
        while let Ok(m) = self.msg_rx.try_recv() {
            match m {
                Msg::Toast(t) => self.show_toast(t),
                Msg::PrintDone(t) => {
                    self.busy = false;
                    match t {
                        Some(t) => self.show_toast(t),
                        None => self.toast = None,
                    }
                }
                Msg::Saved(path, res) => {
                    self.busy = false;
                    match res {
                        Ok(()) => {
                            self.show_toast(t!("Поворот сохранён в файл", "Rotation saved to the file"));
                            self.reload(ctx, path);
                        }
                        Err(e) => self.show_toast(tf!("Не удалось сохранить: {e}", "Couldn't save: {e}")),
                    }
                }
                Msg::Cropped(path, res) => {
                    self.busy = false;
                    match res {
                        Ok(old) => {
                            let kind = picks::UndoKind::Content(path.clone(), old, picks::stamp(&path));
                            self.undo_ops.push(picks::UndoOp { at: Instant::now(), kind });
                            self.crop = None;
                            self.reload(ctx, path);
                            self.show_toast(theme::keys(t!("Снимок обрезан. Отменить — Ctrl+Z", "Image cropped. Undo with Ctrl+Z")));
                        }
                        Err(e) => self.show_toast(tf!("Не удалось обрезать: {e}", "Couldn't crop: {e}")),
                    }
                }
                Msg::Weight(path, params, res) => {
                    if let Some(e) = self.export.as_mut().filter(|e| e.path == path) {
                        e.weight = Some((params, res));
                    }
                }
                Msg::Exported(path, res) => {
                    self.busy = false;
                    match res {
                        Ok(n) => self.show_toast(tf!("Сохранено: «{}», {}", "Saved: “{}”, {}", file_name(&path), human_size(n))),
                        Err(e) => self.show_toast(tf!("Не удалось сохранить: {e}", "Couldn't save: {e}")),
                    }
                }
                Msg::Transferred(kind, done, errors) => self.transferred(ctx, kind, done, errors),
                Msg::Fs(paths) => {
                    self.fs_paths.extend(paths);
                    self.fs_dirty = Some(Instant::now());
                }
            }
        }
        if let Some(t) = self.fs_dirty {
            if t.elapsed() > Duration::from_millis(350) {
                self.refresh_dir(ctx);
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
        if let Some(p) = self.pending.clone() {
            if let Some(content) = self.cache.get(&p.path).cloned() {
                if p.reload {
                    self.activate_reload(content);
                } else {
                    self.activate(p.path, content, p.dir);
                }
            }
        }
    }

    fn activate(&mut self, path: PathBuf, content: Content, dir: f32) {
        let view = self.view();
        self.prev = self.current.take().map(|s| (s, view));
        let now = Instant::now();
        self.current = Some(Shown { path, content, since: now });
        self.crop = None;
        self.trans_start = now;
        self.trans_dir = dir;
        self.trans_fade = self.slideshow.is_some();
        self.trans_dur = if self.trans_fade { SLIDE_TRANSITION } else { TRANSITION };
        if let Some(s) = &mut self.slideshow {
            s.shown_at = now;
        }
        self.pending = None;
        self.reset_xf();
        self.fit = true;
        let z = self.fit_zoom();
        self.zoom = z;
        self.target_zoom = z;
        self.offset = Vec2::ZERO;
        self.target_offset = Vec2::ZERO;
    }

    /// Тот же файл перечитан (изменён на диске или сохранён поворот): без перехода.
    fn activate_reload(&mut self, content: Content) {
        self.pending = None;
        if let Some(cur) = &mut self.current {
            cur.content = content;
        }
        self.crop = None;
        self.reset_xf();
        if self.fit {
            let z = self.fit_zoom();
            self.zoom = z;
            self.target_zoom = z;
        }
    }

    fn reset_xf(&mut self) {
        self.xf = Xf::default();
        self.angle = 0.0;
        self.sx = 1.0;
        self.sy = 1.0;
    }

    pub fn view(&self) -> View {
        View { zoom: self.zoom, offset: self.offset, angle: self.angle, sx: self.sx, sy: self.sy }
    }

    // ───────────── геометрия и зум ─────────────

    pub fn eff_size(e: &Entry, xf: Xf) -> Vec2 {
        if xf.rot.rem_euclid(2) == 1 {
            vec2(e.orig.y, e.orig.x)
        } else {
            e.orig
        }
    }

    pub fn fit_for(&self, size: Vec2, rect: Rect) -> f32 {
        let pad = if self.fullscreen { 0.0 } else { 20.0 };
        let avail = (rect.size() - Vec2::splat(pad * 2.0)).max(Vec2::splat(64.0)) * self.ppp;
        (avail.x / size.x.max(1.0)).min(avail.y / size.y.max(1.0)).min(1.0).max(MIN_ZOOM)
    }

    /// Масштаб «вписать в окно» (не крупнее 100%).
    pub fn fit_zoom(&self) -> f32 {
        let Some(e) = self.entry() else { return 1.0 };
        self.fit_for(Self::eff_size(e, self.xf), self.canvas)
    }

    pub fn zoom_by(&mut self, factor: f32, anchor: Option<Pos2>) {
        self.zoom_to(self.target_zoom * factor, anchor);
    }

    /// Масштаб с сохранением точки под курсором.
    pub fn zoom_to(&mut self, z: f32, anchor: Option<Pos2>) {
        if self.entry().is_none() {
            return;
        }
        let z = z.clamp(MIN_ZOOM.max(self.fit_zoom() * 0.2), MAX_ZOOM);
        let a = anchor.map(|p| p - self.canvas.center()).unwrap_or(Vec2::ZERO);
        let f = z / self.target_zoom;
        self.target_offset = a - (a - self.target_offset) * f;
        self.target_zoom = z;
        self.fit = false;
        self.zoom_toast = Some(Instant::now());
    }

    pub fn clamp_offset(&self, off: Vec2, zoom: f32) -> Vec2 {
        let Some(e) = self.entry() else { return Vec2::ZERO };
        let size = Self::eff_size(e, self.xf) * zoom / self.ppp;
        let ex = ((size - self.canvas.size()) * 0.5).max(Vec2::ZERO);
        vec2(off.x.clamp(-ex.x, ex.x), off.y.clamp(-ex.y, ex.y))
    }

    /// Экспоненциальное сглаживание зума, сдвига, поворота и отражений.
    pub fn animate(&mut self, ctx: &egui::Context) {
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let k = 1.0 - (-dt * 15.0).exp();
        if self.fit {
            self.target_zoom = self.fit_zoom();
            self.target_offset = Vec2::ZERO;
        } else if !self.dragging {
            self.target_offset = self.clamp_offset(self.target_offset, self.target_zoom);
        }

        let mut moving = false;
        if (self.target_zoom - self.zoom).abs() > self.target_zoom * 1e-4 {
            self.zoom += (self.target_zoom - self.zoom) * k;
            moving = true;
        } else {
            self.zoom = self.target_zoom;
        }
        if !self.dragging {
            if (self.target_offset - self.offset).length() > 0.1 {
                self.offset += (self.target_offset - self.offset) * k;
                moving = true;
            } else {
                self.offset = self.target_offset;
            }
        }
        let kr = 1.0 - (-dt * 13.0).exp();
        let mut approach = |v: &mut f32, t: f32| {
            if (t - *v).abs() > 1e-3 {
                *v += (t - *v) * kr;
                moving = true;
            } else {
                *v = t;
            }
        };
        approach(&mut self.angle, self.xf.rot as f32 * std::f32::consts::FRAC_PI_2);
        approach(&mut self.sx, if self.xf.fx { -1.0 } else { 1.0 });
        approach(&mut self.sy, if self.xf.fy { -1.0 } else { 1.0 });
        if moving {
            ctx.request_repaint();
        }
    }

    // ───────────── ввод ─────────────

    fn handle_input(&mut self, ctx: &egui::Context) {
        let mut acts = Vec::new();
        let modal = self.modal_open();
        let slideshow = self.slideshow.is_some();
        let (active, dropped) = ctx.input_mut(|i| {
            if modal {
                if i.key_pressed(Key::Escape) {
                    acts.push(Action::Escape);
                }
                if self.confirm.is_some() && i.key_pressed(Key::Enter) {
                    acts.push(Action::ConfirmDelete);
                }
                if self.rename.is_some() && i.key_pressed(Key::Enter) {
                    acts.push(Action::ConfirmRename);
                }
                return (true, None);
            }
            // В режиме обрезки работают только её клавиши.
            if let Some(c) = &mut self.crop {
                if i.key_pressed(Key::Escape) {
                    acts.push(Action::Escape);
                }
                if i.key_pressed(Key::Enter) {
                    acts.push(Action::SaveAs);
                }
                if i.consume_key(Modifiers::COMMAND, Key::S) {
                    acts.push(Action::CropSave);
                }
                if i.events.iter().any(|e| matches!(e, egui::Event::Copy)) {
                    acts.push(Action::CopyImage);
                }
                let step = if i.modifiers.shift { 10.0 } else { 1.0 };
                for (key, d) in [
                    (Key::ArrowLeft, vec2(-step, 0.0)),
                    (Key::ArrowRight, vec2(step, 0.0)),
                    (Key::ArrowUp, vec2(0.0, -step)),
                    (Key::ArrowDown, vec2(0.0, step)),
                ] {
                    if i.key_pressed(key) {
                        c.nudge(d);
                    }
                }
                for (key, act) in [
                    (Key::Plus, Action::ZoomIn),
                    (Key::Equals, Action::ZoomIn),
                    (Key::Minus, Action::ZoomOut),
                    (Key::Num0, Action::Fit),
                    (Key::Num1, Action::Actual),
                ] {
                    if i.key_pressed(key) {
                        acts.push(act);
                    }
                }
                return (true, None);
            }
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy))
                || (i.modifiers.command && i.key_pressed(Key::C));
            if copy {
                acts.push(if i.modifiers.shift { Action::CopyPath } else { Action::CopyImage });
            }
            if i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
                acts.push(Action::SaveAs);
            }
            let cmd = [
                (Key::O, Action::Open),
                (Key::P, Action::Print),
                (Key::S, Action::Save),
                (Key::Z, Action::Undo),
            ];
            for (key, act) in cmd {
                if i.consume_key(Modifiers::COMMAND, key) {
                    acts.push(act);
                }
            }
            // Привычные для Mac: ⌘⌫ — в Корзину, ⌃⌘F — полный экран.
            if cfg!(target_os = "macos") {
                if i.consume_key(Modifiers::COMMAND, Key::Backspace) {
                    acts.push(Action::Delete);
                }
                if i.consume_key(Modifiers::COMMAND | Modifiers::CTRL, Key::F) {
                    acts.push(Action::Fullscreen);
                }
            }
            if !i.modifiers.command && !i.modifiers.alt {
                App::pick_keys(i, &mut acts);
                let shift = i.modifiers.shift;
                let map = [
                    (Key::ArrowRight, Action::Next),
                    (Key::PageDown, Action::Next),
                    (Key::Space, if slideshow { Action::SlidePause } else { Action::Next }),
                    (Key::ArrowLeft, Action::Prev),
                    (Key::PageUp, Action::Prev),
                    (Key::Backspace, Action::Prev),
                    (Key::Home, Action::First),
                    (Key::End, Action::Last),
                    (Key::Plus, Action::ZoomIn),
                    (Key::Equals, Action::ZoomIn),
                    (Key::Minus, Action::ZoomOut),
                    (Key::Num0, Action::Fit),
                    (Key::Num1, Action::Actual),
                    (Key::R, if shift { Action::RotCcw } else { Action::RotCw }),
                    (Key::L, Action::RotCcw),
                    (Key::H, Action::FlipH),
                    (Key::V, Action::FlipV),
                    (Key::F, Action::Fullscreen),
                    (Key::F11, Action::Fullscreen),
                    (Key::F5, Action::Slideshow),
                    (Key::Escape, Action::Escape),
                    (Key::T, Action::Theme),
                    (Key::I, Action::Info),
                    (Key::S, Action::Strip),
                    (Key::C, Action::Compare),
                    (Key::B, Action::Checker),
                    (Key::P, Action::Pixel),
                    (Key::X, Action::Crop),
                    (Key::Delete, Action::Delete),
                ];
                for (key, act) in map {
                    if i.key_pressed(key) {
                        acts.push(act);
                    }
                }
            }
            if i.pointer.button_pressed(PointerButton::Extra1) {
                acts.push(Action::Prev);
            }
            if i.pointer.button_pressed(PointerButton::Extra2) {
                acts.push(Action::Next);
            }
            let active = i.pointer.delta() != Vec2::ZERO
                || i.pointer.any_down()
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. }));
            let dropped = i.raw.dropped_files.iter().find_map(|f| f.path.clone());
            (active, dropped)
        });
        if active {
            self.last_activity = Instant::now();
        }
        if let Some(p) = dropped {
            self.open_path(ctx, p);
        }
        self.actions.extend(acts);
    }

    fn run_actions(&mut self, ctx: &egui::Context) {
        for act in std::mem::take(&mut self.actions) {
            let has = self.entry().is_some();
            // Ручная навигация в слайд-шоу перезапускает отсчёт.
            if matches!(act, Action::Next | Action::Prev | Action::First | Action::Last | Action::GoTo(_)) {
                if let Some(s) = &mut self.slideshow {
                    s.shown_at = Instant::now();
                }
            }
            match act {
                Action::Open => self.open_dialog(ctx),
                Action::Update => self.update = Some(update::Updater::new(ctx)),
                Action::Next => self.step(ctx, 1),
                Action::Prev => self.step(ctx, -1),
                Action::First if !self.files.is_empty() => self.go_to(ctx, 0, -1.0),
                Action::Last if !self.files.is_empty() => self.go_to(ctx, self.files.len() - 1, 1.0),
                Action::GoTo(i) if i != self.index && i < self.files.len() => {
                    let dir = if i > self.index { 1.0 } else { -1.0 };
                    self.go_to(ctx, i, dir);
                }
                Action::ZoomIn => self.zoom_by(ZOOM_STEP, None),
                Action::ZoomOut => self.zoom_by(1.0 / ZOOM_STEP, None),
                Action::Fit => {
                    self.fit = true;
                    self.zoom_toast = Some(Instant::now());
                }
                Action::Actual => self.zoom_to(1.0, None),
                Action::RotCw | Action::RotCcw if has => {
                    self.xf.rot += if act == Action::RotCw { 1 } else { -1 };
                    if !self.fit {
                        self.target_offset = Vec2::ZERO;
                    }
                }
                Action::FlipH if has => self.xf.fx = !self.xf.fx,
                Action::FlipV if has => self.xf.fy = !self.xf.fy,
                Action::Save if has => self.save_transform(),
                Action::Print if has => {
                    self.print_ui = Some(printui::PrintUi::default());
                }
                Action::Print => self.show_toast(t!("Нечего печатать — откройте изображение", "Nothing to print. Open an image first")),
                Action::Theme => {
                    self.dark = !self.dark;
                    theme::set_dark(ctx, self.dark);
                }
                Action::Fullscreen => {
                    ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!self.fullscreen));
                }
                Action::Escape => self.escape(ctx),
                Action::Reveal => {
                    if let Some(cur) = &self.current {
                        #[cfg(windows)]
                        sysutil::reveal_in_explorer(&cur.path);
                        #[cfg(target_os = "macos")]
                        macos::reveal_in_finder(&cur.path);
                        #[cfg(all(unix, not(target_os = "macos")))]
                        linux::reveal_in_file_manager(&cur.path);
                    }
                }
                Action::CopyPath => {
                    if let Some(cur) = &self.current {
                        let text = cur.path.display().to_string();
                        ctx.output_mut(|o| o.copied_text = text);
                        self.show_toast(t!("Путь скопирован", "Path copied"));
                    }
                }
                Action::CopyImage if has => self.copy_image(ctx),
                Action::Delete => {
                    if let Some(cur) = &self.current {
                        let path = cur.path.clone();
                        self.ask_delete(ctx, vec![path]);
                    }
                }
                Action::MarksDelete => {
                    let files = self.marked_here();
                    self.ask_delete(ctx, files);
                }
                Action::MarksCopy => {
                    let files = self.marked_here();
                    self.send_to_folder(ctx, files, picks::Transfer::Copy, true);
                }
                Action::MarksMove => {
                    let files = self.marked_here();
                    self.send_to_folder(ctx, files, picks::Transfer::Move, true);
                }
                Action::MoveTo | Action::MoveToOther | Action::CopyTo | Action::CopyToOther => {
                    let files = self.current.iter().map(|c| c.path.clone()).collect();
                    let mv = matches!(act, Action::MoveTo | Action::MoveToOther);
                    let ask = matches!(act, Action::MoveToOther | Action::CopyToOther);
                    let kind = if mv { picks::Transfer::Move } else { picks::Transfer::Copy };
                    self.send_to_folder(ctx, files, kind, ask);
                }
                Action::Mark => self.toggle_mark(),
                Action::OnlyMarked => self.toggle_only_marked(ctx),
                Action::MarksClear => self.clear_marks(ctx),
                Action::Rename if !self.busy => self.open_rename(),
                Action::ConfirmRename => self.apply_rename(ctx),
                Action::Crop if has && !self.busy => self.start_crop(ctx),
                Action::CropSave if has => self.save_crop(),
                Action::SaveAs if has && !self.busy => self.open_export(ctx),
                Action::ExportSave => self.export_pick(),
                Action::ConfirmDelete => {
                    if let Some(files) = self.confirm.take() {
                        if self.dont_ask {
                            self.confirm_delete = false;
                        }
                        self.delete(ctx, files);
                    }
                }
                Action::Undo => self.undo(ctx),
                Action::UndoDelete => self.undo_delete(ctx),
                Action::Info => self.show_info = !self.show_info,
                Action::Strip => self.show_strip = !self.show_strip,
                Action::Compare => self.toggle_compare(ctx),
                Action::Slideshow => {
                    if self.slideshow.is_some() {
                        self.stop_slideshow(ctx);
                    } else {
                        self.start_slideshow(ctx);
                    }
                }
                Action::SlidePause => {
                    if let Some(s) = &mut self.slideshow {
                        s.paused = !s.paused;
                        s.shown_at = Instant::now();
                        let t = if s.paused { t!("Пауза", "Paused") } else { t!("Слайд-шоу продолжается", "Slideshow resumed") };
                        self.show_toast(t);
                    }
                }
                Action::Checker => {
                    self.checker = !self.checker;
                    let t = if self.checker { t!("Шахматный фон: вкл.", "Checkerboard: on") } else { t!("Шахматный фон: выкл.", "Checkerboard: off") };
                    self.show_toast(t);
                }
                Action::Pixel => {
                    self.pixel = !self.pixel;
                    let t = if self.pixel { t!("Пиксельный режим: вкл.", "Pixel mode: on") } else { t!("Пиксельный режим: выкл.", "Pixel mode: off") };
                    self.show_toast(t);
                    // Фильтр текстуры задаётся при загрузке — перечитываем.
                    self.cache.clear();
                    if let Some(p) = self.current.as_ref().map(|c| c.path.clone()) {
                        self.reload(ctx, p);
                    }
                }
                Action::Sort(key) => {
                    self.sort = key;
                    self.resort(ctx);
                }
                Action::SortReverse => {
                    self.sort_rev = !self.sort_rev;
                    self.resort(ctx);
                }
                _ => {}
            }
        }
    }

    fn escape(&mut self, ctx: &egui::Context) {
        if let Some(u) = &self.update {
            // Начатую установку не прерываем.
            if !u.installing() {
                self.update = None;
            }
            return;
        }
        if self.confirm.take().is_some()
            || self.print_ui.take().is_some()
            || self.export.take().is_some()
            || self.rename.take().is_some()
            || self.crop.take().is_some()
        {
            return;
        }
        if self.slideshow.is_some() {
            self.stop_slideshow(ctx);
        } else if self.compare.is_some() {
            self.compare = None;
        } else if self.fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
    }

    fn resort(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.watched_dir.clone() else { return };
        let cur = self.current_path();
        self.files = self.listing(&dir);
        if let Some(i) = cur.and_then(|c| self.files.iter().position(|p| *p == c)) {
            self.index = i;
        }
        self.strip_seen = None;
        self.schedule(ctx);
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let mut dlg = rfd::FileDialog::new()
            .set_title(t!("Открыть изображение", "Open an image"))
            .add_filter(t!("Изображения", "Images"), &loader::all_exts())
            .add_filter(t!("Все файлы", "All files"), &["*"]);
        if let Some(dir) = self.current.as_ref().and_then(|c| c.path.parent()) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(path) = dlg.pick_file() {
            self.open_path(ctx, path);
        }
    }

    // ───────────── удаление ─────────────

    fn ask_delete(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        if files.is_empty() || self.busy {
            return;
        }
        if self.confirm_delete {
            self.dont_ask = false;
            self.confirm = Some(files);
        } else {
            self.delete(ctx, files);
        }
    }

    fn delete(&mut self, ctx: &egui::Context, files: Vec<PathBuf>) {
        // Общее время — признак того, что файлы удалены и вернутся вместе.
        let at = Instant::now();
        for path in &files {
            let marked = self.marks.remove(path);
            self.pending_deletes.push(PendingDelete { path: path.clone(), at, marked });
        }
        self.remove_from_list(ctx, &files);
    }

    /// Отменяет последнее действие: удаление, перемещение, переименование или обрезку.
    fn undo(&mut self, ctx: &egui::Context) {
        let deleted = self.pending_deletes.last().map(|d| d.at);
        match self.undo_ops.last().map(|o| o.at) {
            Some(t) if deleted.is_none_or(|d| t > d) => {
                if !self.busy {
                    self.undo_op(ctx);
                }
            }
            _ => self.undo_delete(ctx),
        }
    }

    fn undo_delete(&mut self, ctx: &egui::Context) {
        let Some(at) = self.pending_deletes.last().map(|d| d.at) else {
            self.show_toast(t!("Нечего отменять", "Nothing to undo"));
            return;
        };
        let (back, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_deletes).into_iter().partition(|d| d.at == at);
        self.pending_deletes = keep;
        self.marks.extend(back.iter().filter(|d| d.marked).map(|d| d.path.clone()));
        self.show_restored(ctx, &back[0].path);
        self.show_toast(t!("Удаление отменено", "Deletion undone"));
    }

    /// Отправляет в корзину удаления, срок отмены которых истёк (или все сразу).
    fn commit_deletes(&mut self, all: bool) {
        let (due, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending_deletes)
            .into_iter()
            .partition(|d| all || d.at.elapsed().as_secs_f32() >= UNDO_WINDOW);
        self.pending_deletes = keep;
        if due.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = due.into_iter().map(|d| d.path).collect();
        if all {
            let _ = recycle(&paths);
        } else {
            let tx = self.msg_tx.clone();
            std::thread::spawn(move || {
                if let Err(e) = recycle(&paths) {
                    let _ = tx.send(Msg::Toast(tf!("Не удалось удалить: {e}", "Couldn't delete: {e}")));
                }
            });
        }
    }

    // ───────────── сравнение и слайд-шоу ─────────────

    fn toggle_compare(&mut self, ctx: &egui::Context) {
        if self.compare.take().is_some() {
            return;
        }
        let Some(cur) = self.current.clone().filter(|c| c.content.is_ok()) else { return };
        if self.files.len() < 2 {
            self.show_toast(t!("Для сравнения нужен второй снимок в папке", "To compare, the folder needs a second image"));
            return;
        }
        self.compare = Some((cur, self.xf));
        self.step(ctx, 1);
        self.show_toast(t!("Сравнение: ←/→ меняют правый снимок, Esc — выход", "Compare: ←/→ change the right image, Esc to exit"));
    }

    fn start_slideshow(&mut self, ctx: &egui::Context) {
        if self.files.len() < 2 {
            self.show_toast(t!("Для слайд-шоу нужно несколько снимков", "A slideshow needs several images"));
            return;
        }
        self.compare = None;
        let was_fullscreen = self.fullscreen;
        if !was_fullscreen {
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
        }
        self.slideshow = Some(Slideshow { paused: false, was_fullscreen, shown_at: Instant::now() });
        self.show_toast(tf!("Слайд-шоу · {} с · пробел — пауза, Esc — выход", "Slideshow · {} s · Space to pause, Esc to exit", self.slide_interval));
        self.last_activity = Instant::now() - Duration::from_secs(10);
    }

    pub fn stop_slideshow(&mut self, ctx: &egui::Context) {
        if let Some(s) = self.slideshow.take() {
            if !s.was_fullscreen {
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            }
        }
    }

    fn tick_slideshow(&mut self, ctx: &egui::Context) {
        let Some(s) = &self.slideshow else { return };
        if s.paused || self.pending.is_some() || self.modal_open() {
            return;
        }
        let el = s.shown_at.elapsed().as_secs_f32();
        if el >= self.slide_interval {
            self.step(ctx, 1);
        } else {
            ctx.request_repaint_after(Duration::from_secs_f32((self.slide_interval - el).min(0.05).max(0.01)));
        }
    }

    // ───────────── файловые операции ─────────────

    fn save_transform(&mut self) {
        let Some(cur) = &self.current else { return };
        if self.xf.is_identity() {
            self.show_toast(t!("Поворот не менялся — сохранять нечего", "The image has not been rotated, nothing to save"));
            return;
        }
        if !edit::can_save(&cur.path) {
            let ext = loader::ext_of(&cur.path).to_uppercase();
            self.show_toast(tf!("Сохранение поворота для {ext} не поддерживается", "Saving rotation is not supported for {ext}"));
            return;
        }
        if self.busy {
            return;
        }
        self.busy = true;
        let (path, xf, tx) = (cur.path.clone(), self.xf, self.msg_tx.clone());
        std::thread::spawn(move || {
            let res = edit::save(&path, xf);
            let _ = tx.send(Msg::Saved(path, res));
        });
        self.show_toast(t!("Сохранение…", "Saving…"));
    }

    fn save_crop(&mut self) {
        let (Some(cur), Some(c)) = (&self.current, &self.crop) else { return };
        if self.busy {
            return;
        }
        if c.is_full() {
            self.show_toast(t!("Рамка охватывает весь снимок — обрезать нечего", "The frame covers the whole image, nothing to crop"));
            return;
        }
        let animated = cur.content.as_ref().is_ok_and(|e| e.frames.len() > 1);
        if !edit::can_save(&cur.path) || animated {
            self.show_toast(t!("Этот формат нельзя перезаписать — сохраните копию", "This format can't be overwritten. Save a copy instead"));
            return;
        }
        let (path, xf, crop, tx) = (cur.path.clone(), self.xf, c.pixels(), self.msg_tx.clone());
        self.busy = true;
        self.show_toast(t!("Сохранение…", "Saving…"));
        self.jobs.push(std::thread::spawn(move || {
            let res = std::panic::catch_unwind(|| export::overwrite(&path, xf, Some(crop)))
                .unwrap_or_else(|_| Err(t!("сбой кодировщика", "the encoder failed").into()));
            let _ = tx.send(Msg::Cropped(path, res));
        }));
    }

    fn copy_image(&mut self, ctx: &egui::Context) {
        let Some(cur) = &self.current else { return };
        let (path, xf, tx, ctx) = (cur.path.clone(), self.xf, self.msg_tx.clone(), ctx.clone());
        let crop = self.crop.as_ref().map(|c| c.pixels());
        self.show_toast(t!("Копирование…", "Copying…"));
        std::thread::spawn(move || {
            let read = match crop {
                Some(_) => export::load(&path, xf, crop).map(|s| s.img.into_rgba8()),
                None => loader::load_full(&path).map(|img| xf.apply(img)),
            };
            let res = read.and_then(|img| {
                let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
                cb.set_image(arboard::ImageData {
                    width: img.width() as usize,
                    height: img.height() as usize,
                    bytes: std::borrow::Cow::Owned(img.into_raw()),
                })
                .map_err(|e| e.to_string())
            });
            let msg = match res {
                Ok(()) => t!("Изображение скопировано в буфер обмена", "Image copied to the clipboard").to_string(),
                Err(e) => tf!("Не удалось скопировать: {e}", "Couldn't copy: {e}"),
            };
            let _ = tx.send(Msg::Toast(msg));
            ctx.request_repaint();
        });
    }

    /// Миниатюры, запрошенные интерфейсом за этот кадр.
    fn request_thumbs(&mut self) {
        let mut seen = HashSet::new();
        let want: Vec<PathBuf> = std::mem::take(&mut self.thumb_want)
            .into_iter()
            .filter(|p| !self.thumbs.contains_key(p) && seen.insert(p.clone()))
            .collect();
        if want != self.thumb_requested {
            self.thumb_pool.request(want.clone(), THUMB_SIDE);
            self.thumb_requested = want;
        }
        if self.thumbs.len() > 500 {
            let n = self.files.len();
            let i = self.index;
            let keep: HashSet<&PathBuf> =
                (0..n).filter(|k| k.abs_diff(i) < 150).map(|k| &self.files[k]).collect();
            self.thumbs.retain(|p, _| keep.contains(p));
        }
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let title = match &self.current {
            Some(c) => format!("{} — {APP_NAME}", file_name(&c.path)),
            None => APP_NAME.to_string(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn apply_opacity(&mut self) {
        let changed = (self.opacity - self.applied_opacity).abs() > 1e-3;
        if (changed || self.opacity < 0.999) && self.hwnd != 0 {
            #[cfg(windows)]
            sysutil::set_window_opacity(self.hwnd, self.opacity);
            #[cfg(target_os = "macos")]
            macos::set_window_opacity(self.hwnd, self.opacity);
            #[cfg(all(unix, not(target_os = "macos")))]
            linux::set_window_opacity(self.hwnd, self.opacity);
            self.applied_opacity = self.opacity;
        }
    }

    /// Прозрачность окна: в Linux — только под X11 (в Wayland её задаёт композитор).
    pub fn opacity_supported(&self) -> bool {
        cfg!(any(windows, target_os = "macos")) || self.hwnd != 0
    }

    pub fn set_single_window(&mut self, on: bool) {
        self.single_window = on;
        if let Some(flag) = multi_window_flag() {
            if on {
                let _ = std::fs::remove_file(flag);
            } else {
                if let Some(d) = flag.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(flag, b"");
            }
        }
    }
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(c) = &mut self.capture {
            c.inject(raw);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("dark_mode", self.dark.to_string());
        storage.set_string("lang", self.lang.clone());
        storage.set_string("maximized", self.maximized.to_string());
        storage.set_string("opacity", format!("{:.3}", self.opacity));
        storage.set_string("checker", self.checker.to_string());
        storage.set_string("pixel", self.pixel.to_string());
        storage.set_string("sort", self.sort.as_str().to_string());
        storage.set_string("sort_rev", self.sort_rev.to_string());
        storage.set_string("slide_interval", self.slide_interval.to_string());
        storage.set_string("confirm_delete", self.confirm_delete.to_string());
        storage.set_string("export_format", self.export_params.format.key().to_string());
        storage.set_string("export_quality", self.export_params.quality.to_string());
        storage.set_string("export_meta", self.export_params.keep_meta.to_string());
        storage.set_string("dest_dir", self.dest_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default());
        let mut marks: Vec<String> = self.marks.iter().filter_map(|p| p.to_str().map(str::to_string)).collect();
        marks.sort();
        storage.set_string("marks", marks.join("\n"));
        storage.set_string("strip", self.show_strip.to_string());
        storage.set_string("info", self.show_info.to_string());
        storage.set_string("updates", self.updates.to_string());
        // Пустое значение не разберётся как WindowSettings — геометрия не восстановится.
        storage.set_string("window", String::new());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for j in self.jobs.drain(..) {
            let _ = j.join();
        }
        self.commit_deletes(true);
        #[cfg(all(unix, not(target_os = "macos")))]
        if self.single_window {
            linux::stop_instance();
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.ppp = ctx.pixels_per_point();
        self.fullscreen = ctx.input(|i| i.viewport().fullscreen).unwrap_or(false);
        if let Some(m) = ctx.input(|i| i.viewport().maximized) {
            self.maximized = m;
        }
        #[cfg(windows)]
        {
            self.hwnd = hwnd_of(frame);
        }
        #[cfg(target_os = "macos")]
        {
            self.hwnd = macos::window_of(frame);
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            self.hwnd = linux::x11_window_of(frame);
        }
        self.apply_opacity();
        if let Some(p) = self.initial.take() {
            self.open_path(ctx, p);
        }
        self.poll(ctx);
        self.update_tick(ctx);
        self.handle_input(ctx);
        self.commit_deletes(false);
        self.jobs.retain(|j| !j.is_finished());
        // Прежние снимки для отмены хранятся в памяти — держим только последние.
        while self.undo_ops.len() > 20 {
            self.undo_ops.remove(0);
        }
        if !self.pending_deletes.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        // Плавная смена палитры при переключении темы.
        let t = ctx.animate_bool_with_time(Id::new("theme_t"), self.dark, 0.35);
        let pal = Palette::blend(t);
        let info_t = ctx.animate_bool_with_time(Id::new("info_t"), self.show_info, 0.25);
        let panel_w = ui::INFO_W * view::ease_out_cubic(info_t);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(pal.canvas))
            .show(ctx, |ui| {
                // На узком окне панель сведений накладывается поверх, не сжимая холст.
                let cut = if ui.max_rect().width() >= 900.0 { panel_w } else { 0.0 };
                self.canvas_ui(ui, &pal, cut)
            });
        if panel_w > 0.5 {
            self.info_panel(ctx, &pal, panel_w);
        }
        self.capture_tick(ctx);
        self.overlays(ctx, &pal);
        self.modals(ctx, &pal);
        self.request_thumbs();
        self.run_actions(ctx);
        self.tick_slideshow(ctx);
        self.update_title(ctx);
    }
}

// ───────────────────────────── утилиты ─────────────────────────────

pub fn tex_options(nearest: bool) -> TextureOptions {
    TextureOptions {
        magnification: if nearest { TextureFilter::Nearest } else { TextureFilter::Linear },
        minification: TextureFilter::Linear,
        wrap_mode: TextureWrapMode::ClampToEdge,
        mipmap_mode: Some(TextureFilter::Linear),
    }
}

fn make_entry(ctx: &egui::Context, path: &Path, d: loader::Decoded, nearest: bool) -> Entry {
    let name = path.to_string_lossy();
    let frames: Vec<(TextureHandle, f32)> = d
        .frames
        .into_iter()
        .enumerate()
        .map(|(i, (img, dur))| (ctx.load_texture(format!("{name}#{i}"), img, tex_options(nearest)), dur.as_secs_f32()))
        .collect();
    let total = frames.iter().map(|f| f.1).sum();
    Entry {
        frames,
        orig: vec2(d.orig_size[0] as f32, d.orig_size[1] as f32),
        format: d.format,
        file_size: d.file_size,
        modified: d.modified,
        has_alpha: d.has_alpha,
        total,
        hist: d.hist,
        meta: d.meta,
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string())
}

pub fn human_size(b: u64) -> String {
    let b = b as f64;
    if b < 1024.0 {
        tf!("{b:.0} Б", "{b:.0} B")
    } else if b < 1024.0 * 1024.0 {
        tf!("{:.1} КБ", "{:.1} KB", b / 1024.0)
    } else if b < 1024.0 * 1024.0 * 1024.0 {
        tf!("{:.1} МБ", "{:.1} MB", b / 1024.0 / 1024.0)
    } else {
        tf!("{:.2} ГБ", "{:.2} GB", b / 1024.0 / 1024.0 / 1024.0)
    }
}

#[cfg(windows)]
pub fn hwnd_of(frame: &eframe::Frame) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
        _ => 0,
    }
}
