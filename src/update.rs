//! Обновление программы: раз в день спросить у GitHub номер последней версии,
//! скачать её по просьбе пользователя, сверить контрольную сумму и поставить.
//!
//! Скачивает curl: он есть в Windows 10+, macOS и почти любом Linux (запасной — wget).
//! Кроме самого запроса к GitHub ничего не отправляется.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use eframe::egui;

const API: &str = "https://api.github.com/repos/vladimirdeynichenko/rilux/releases/latest";
pub const PAGE: &str = "https://github.com/vladimirdeynichenko/rilux/releases/latest";
const FILES: &str = "https://github.com/vladimirdeynichenko/rilux/releases/download/";
/// Для проверок: адрес `file:` с ответом вместо GitHub, файлы берутся рядом с ним.
const TEST: &str = "RILUX_UPDATE_API";
const TEMP: &str = "rilux-update-";
pub const NOW: &str = env!("CARGO_PKG_VERSION");
const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;

const ASSET: &str = if cfg!(windows) {
    "-windows.zip"
} else if cfg!(target_os = "macos") {
    "-macos.dmg"
} else if cfg!(target_arch = "x86_64") {
    "-linux-x86_64.tar.gz"
} else {
    "-нет-сборки"
};

// ───────────────────────────── последняя версия ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// Адрес, размер и SHA-256 файла для этой системы.
    file: Option<(String, u64, String)>,
}

fn numbers(v: &str) -> Option<Vec<u32>> {
    v.trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect()
}

fn newer(v: &str, than: &str) -> bool {
    matches!((numbers(v), numbers(than)), (Some(a), Some(b)) if a > b)
}

/// Ответ GitHub. `files` — начало адреса, с которого разрешено скачивать.
fn parse(json: &str, files: &str) -> Result<Release, String> {
    let j: serde_json::Value = serde_json::from_str(json).map_err(|e| tf!("непонятный ответ GitHub: {e}", "unexpected reply from GitHub: {e}"))?;
    let version = j["tag_name"].as_str().map(|t| t.trim_start_matches('v').to_string()).filter(|v| numbers(v).is_some());
    let file = j["assets"].as_array().into_iter().flatten().find_map(|a| {
        let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(files) && u.ends_with(ASSET))?;
        let sum = a["digest"].as_str()?.strip_prefix("sha256:").filter(|s| s.len() == 64)?;
        Some((url.to_string(), a["size"].as_u64()?, sum.to_lowercase()))
    });
    Ok(Release {
        version: version.ok_or(t!("в ответе GitHub нет номера версии", "GitHub's reply has no version number"))?,
        notes: j["body"].as_str().unwrap_or_default().into(),
        file,
    })
}

fn testing() -> Option<String> {
    std::env::var(TEST).ok().filter(|a| a.starts_with("file:"))
}

/// Узнать последнюю версию и запомнить её.
fn latest() -> Result<Release, String> {
    let (api, files) = match testing() {
        Some(a) => (a.clone(), a[..a.rfind('/').map_or(0, |i| i + 1)].to_string()),
        None => (API.into(), FILES.into()),
    };
    let dir = temp_dir()?;
    let res = fetch(&api, &dir, "latest.json", 30, &AtomicBool::new(false), &|_| {})
        .and_then(|_| std::fs::read_to_string(dir.join("latest.json")).map_err(|e| e.to_string()));
    let _ = std::fs::remove_dir_all(&dir);
    let res = res.and_then(|t| parse(&t, &files));
    let mut m = Memo::load();
    match &res {
        Ok(r) => (m.checked, m.latest) = (now(), r.version.clone()),
        Err(_) => m.checked = now().saturating_sub(DAY - HOUR), // ещё раз через час
    }
    m.save();
    res
}

// ───────────────────────────── скачивание ─────────────────────────────

/// Команда без чёрного окна консоли в Windows.
fn command(exe: impl AsRef<std::ffi::OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    c.stdin(Stdio::null()).stdout(Stdio::null());
    c
}

/// Программа Windows по полному пути: рядом с нами не должна подхватиться чужая.
fn system(name: &str) -> PathBuf {
    match std::env::var_os("SystemRoot") {
        Some(r) if cfg!(windows) => PathBuf::from(r).join("System32").join(name),
        _ => name.trim_end_matches(".exe").into(),
    }
}

fn fetch(url: &str, dir: &Path, name: &str, seconds: u32, stop: &AtomicBool, got: &dyn Fn(u64)) -> Result<(), String> {
    let mut c = command(system("curl.exe"));
    c.args(["-fsSL", "-A", "rilux", "--connect-timeout", "15", "--max-time", &seconds.to_string()]);
    if url.starts_with("https:") {
        c.args(["--proto", "=https"]);
    }
    // Имя файла без папки: путь с кириллицей понимают не все сборки curl.
    c.args(["-o", name, "--", url]).current_dir(dir).stderr(Stdio::piped());
    let mut started = c.spawn();
    if started.is_err() && cfg!(target_os = "linux") {
        let mut w = command("wget");
        w.args(["-nv", "-U", "rilux", "-T", "30", "-t", "2", "-O", name, "--", url]);
        started = w.current_dir(dir).stderr(Stdio::piped()).spawn();
    }
    let mut child = started.map_err(|e| {
        if cfg!(target_os = "linux") { t!("для обновления нужен curl или wget", "curl or wget is needed to update").to_string() } else { tf!("не запускается curl: {e}", "curl does not start: {e}") }
    })?;
    let status = loop {
        if stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(t!("отменено", "cancelled").into());
        }
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        got(std::fs::metadata(dir.join(name)).map_or(0, |m| m.len()));
        std::thread::sleep(Duration::from_millis(80));
    };
    if status.success() {
        return Ok(());
    }
    let mut text = Vec::new();
    if let Some(e) = child.stderr.as_mut() {
        let _ = std::io::Read::read_to_end(e, &mut text);
    }
    let text = String::from_utf8_lossy(&text);
    Err(tf!("нет связи с GitHub ({})", "no connection to GitHub ({})", text.lines().last().unwrap_or(t!("причина неизвестна", "unknown reason")).trim()))
}

/// Новая папка во временных файлах, доступная только этому пользователю.
fn temp_dir() -> Result<PathBuf, String> {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let dir = std::env::temp_dir().join(format!("{TEMP}{}-{t}", std::process::id()));
    #[allow(unused_mut)]
    let mut b = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut b, 0o700);
    b.create(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// Убрать скачанное в прошлый раз: в Windows установщик работает уже после выхода программы.
fn clean() {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let old = e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > HOUR));
        if old && e.file_name().to_string_lossy().starts_with(TEMP) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

fn sha256(p: &Path) -> std::io::Result<String> {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    std::io::copy(&mut std::fs::File::open(p)?, &mut h)?;
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

// ───────────────────────────── установка ─────────────────────────────

/// Что заменять. Копию, поставленную не нашим установщиком, не трогаем.
fn place() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    #[cfg(windows)]
    {
        let ours = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join("Rilux").join("Rilux.exe");
        let same = exe.canonicalize().ok()? == ours.canonicalize().ok()?;
        same.then_some(ours)
    }
    #[cfg(target_os = "macos")]
    {
        let app = exe.ancestors().nth(3)?.to_path_buf();
        // Запуск прямо из образа диска или из карантина: менять там нечего.
        let odd = app.starts_with("/Volumes") || app.to_string_lossy().contains("/AppTranslocation/");
        let probe = app.with_file_name(format!(".rilux-{}", std::process::id()));
        let writable = || std::fs::write(&probe, b"").is_ok() && std::fs::remove_file(&probe).is_ok();
        (app.extension()? == "app" && !odd && writable()).then_some(app)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let ours = PathBuf::from(std::env::var_os("HOME")?).join(".local/bin/rilux");
        let same = exe.canonicalize().ok()? == ours.canonicalize().ok()?;
        same.then_some(ours)
    }
}

fn run(c: &mut Command) -> Result<(), String> {
    let name = Path::new(c.get_program()).file_name().unwrap_or_default().to_string_lossy().into_owned();
    let out = c.stderr(Stdio::piped()).output().map_err(|e| format!("{name}: {e}"))?;
    let err = String::from_utf8_lossy(&out.stderr);
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{name}: {}", err.lines().last().unwrap_or(t!("ошибка", "error")).trim()))
    }
}

/// Папка с установщиком в распакованном архиве: сама папка или вложенная в неё.
#[cfg(not(target_os = "macos"))]
fn unpacked(dir: &Path, script: &str) -> Result<PathBuf, String> {
    let inner = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    std::iter::once(dir.to_path_buf()).chain(inner).find(|p| p.join(script).is_file()).ok_or(t!("в архиве нет установщика", "the archive has no installer").into())
}

/// Windows: установщик новой версии ждёт, пока программа закроется, ставит файлы и снова её открывает.
#[cfg(windows)]
fn install(name: &str, _: &Path, dir: &Path, reopen: Option<&Path>) -> Result<(), String> {
    run(command(system("tar.exe")).args(["-xf", name]).current_dir(dir))?;
    let from = unpacked(dir, "install.ps1")?;
    run(command(from.join("Rilux.exe")).arg("--version")).map_err(|e| tf!("новая версия здесь не запускается: {e}", "the new version does not run here: {e}"))?;
    let mut c = command(system("WindowsPowerShell\\v1.0\\powershell.exe"));
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(from.join("install.ps1")).arg("-Update");
    c.env("RILUX_REOPEN", reopen.unwrap_or(Path::new(""))).stderr(Stdio::null());
    c.spawn().map(drop).map_err(|e| tf!("не запускается установщик: {e}", "the installer does not start: {e}"))
}

#[cfg(target_os = "macos")]
fn install(name: &str, app: &Path, dir: &Path, reopen: Option<&Path>) -> Result<(), String> {
    let disk = dir.join("disk");
    std::fs::create_dir(&disk).map_err(|e| e.to_string())?;
    run(command("hdiutil").args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"]).arg(&disk).arg(dir.join(name)))?;
    let near = |s: &str| app.with_file_name(format!(".Rilux-{s}.app"));
    let (new, old) = (near("new"), near("old"));
    let _ = std::fs::remove_dir_all(&new);
    let _ = std::fs::remove_dir_all(&old);
    let res = run(command("ditto").arg(disk.join("Rilux.app")).arg(&new))
        .and_then(|_| run(command("codesign").args(["--verify", "--deep", "--strict"]).arg(&new)))
        .and_then(|_| run(command(new.join("Contents/MacOS/Rilux")).arg("--version")).map_err(|e| tf!("новая версия здесь не запускается: {e}", "the new version does not run here: {e}")))
        .and_then(|_| std::fs::rename(app, &old).map_err(|e| tf!("не заменяется {}: {e}", "can't replace {}: {e}", app.display())))
        .and_then(|_| {
            std::fs::rename(&new, app).map_err(|e| {
                let _ = std::fs::rename(&old, app);
                tf!("не заменяется {}: {e}", "can't replace {}: {e}", app.display())
            })
        });
    let _ = run(command("hdiutil").args(["detach", "-force"]).arg(&disk));
    let _ = std::fs::remove_dir_all(&new);
    res?;
    let _ = std::fs::remove_dir_all(&old);
    let mut open = vec!["open".into(), "-n".into(), "-a".into(), app.as_os_str().to_owned()];
    open.extend(reopen.map(|p| p.as_os_str().to_owned()));
    relaunch(&open);
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn install(name: &str, exe: &Path, dir: &Path, reopen: Option<&Path>) -> Result<(), String> {
    run(command("tar").args(["-xzf", name]).current_dir(dir))?;
    let from = unpacked(dir, "install.sh")?;
    // Новая версия может не запуститься в старой системе — тогда остаётся прежняя.
    run(command(from.join("rilux")).arg("--version")).map_err(|e| tf!("новая версия здесь не запускается: {e}", "the new version does not run here: {e}"))?;
    run(command("sh").arg(from.join("install.sh")).arg("--no-default"))?;
    let mut open = vec![exe.as_os_str().to_owned()];
    open.extend(reopen.map(|p| p.as_os_str().to_owned()));
    relaunch(&open);
    Ok(())
}

/// Открыть новую версию, когда эта закроется.
#[cfg(unix)]
fn relaunch(cmd: &[std::ffi::OsString]) {
    if testing().is_some() {
        return;
    }
    let wait = r#"n=0; while kill -0 "$0" 2>/dev/null && [ $n -lt 150 ]; do sleep 0.2; n=$((n+1)); done; exec "$@""#;
    let mut c = command("/bin/sh");
    c.arg("-c").arg(wait).arg(std::process::id().to_string()).args(cmd).stderr(Stdio::null());
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let _ = c.spawn();
}

/// Скачать, сверить и поставить. `at` сообщает долю скачанного; 1 — идёт установка.
fn apply(r: &Release, stop: &AtomicBool, reopen: Option<&Path>, at: &dyn Fn(f32)) -> Result<(), String> {
    let to = place().ok_or(t!("эта копия Rilux поставлена не установщиком, обновите её вручную", "this copy of Rilux was not installed by the installer, update it manually"))?;
    let (url, size, sum) = r.file.as_ref().ok_or(t!("в новой версии нет файла для этой системы", "the new version has no file for this system"))?;
    let dir = temp_dir()?;
    let name = url.rsplit('/').next().unwrap_or("rilux");
    let res = fetch(url, &dir, name, 1800, stop, &|n| at((n as f32 / (*size).max(1) as f32).min(0.99))).and_then(|_| {
        let file = dir.join(name);
        let same = std::fs::metadata(&file).is_ok_and(|m| m.len() == *size) && sha256(&file).is_ok_and(|s| s == *sum);
        if !same {
            return Err(t!("файл скачался с ошибкой: контрольная сумма не совпала", "the download is damaged: the checksum does not match").into());
        }
        if stop.load(Ordering::Relaxed) {
            return Err(t!("отменено", "cancelled").into());
        }
        at(1.0);
        install(name, &to, &dir, reopen)
    });
    // В Windows из этой папки сейчас работает установщик, её уберёт `clean`.
    if cfg!(not(windows)) || res.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    res
}

/// `rilux --update`: обновиться без окна.
pub fn console() -> Result<(), String> {
    let r = latest()?;
    if !newer(&r.version, NOW) {
        println!("{}", tf!("Rilux {NOW} — последняя версия", "Rilux {NOW} is the latest version"));
        return Ok(());
    }
    println!("Rilux {NOW} → {}", r.version);
    apply(&r, &AtomicBool::new(false), None, &|_| {})
}

// ───────────────────────────── когда напоминать ─────────────────────────────

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Что известно об обновлениях; хранится в `update.ini` рядом с настройками.
#[derive(Default, Debug, PartialEq)]
struct Memo {
    checked: u64,
    latest: String,
    /// До этого времени не напоминать.
    later: u64,
    skip: String,
}

impl Memo {
    fn load() -> Self {
        let text = crate::settings_dir().and_then(|d| std::fs::read_to_string(d.join("update.ini")).ok());
        Self::from_text(&text.unwrap_or_default())
    }

    fn from_text(text: &str) -> Self {
        let get = |k: &str| text.lines().filter_map(|l| l.split_once('=')).find(|l| l.0 == k).map_or("", |l| l.1.trim());
        Memo {
            checked: get("checked").parse().unwrap_or(0),
            latest: get("latest").into(),
            later: get("later").parse().unwrap_or(0),
            skip: get("skip").into(),
        }
    }

    fn to_text(&self) -> String {
        format!("checked={}\nlatest={}\nlater={}\nskip={}\n", self.checked, self.latest, self.later, self.skip)
    }

    fn save(&self) {
        if let Some(d) = crate::settings_dir() {
            let _ = std::fs::create_dir_all(&d).and_then(|_| std::fs::write(d.join("update.ini"), self.to_text()));
        }
    }

    /// Время в будущем — часы переводили.
    fn due(&self, now: u64) -> bool {
        self.checked > now || now - self.checked >= DAY
    }

    fn news(&self, now: u64, version: &str) -> Option<String> {
        let quiet = self.later > now && self.later <= now + DAY;
        (newer(&self.latest, version) && self.latest != self.skip && !quiet).then(|| self.latest.clone())
    }
}

/// Версия, о которой стоит сообщить.
pub fn news() -> Option<String> {
    Memo::load().news(now(), NOW)
}

/// Напомнить завтра.
pub fn later() {
    let mut m = Memo::load();
    m.later = now() + DAY;
    m.save();
}

/// Не напоминать об этой версии.
pub fn skip(version: &str) {
    let mut m = Memo::load();
    m.skip = version.into();
    m.save();
}

/// Раз в день узнать последнюю версию в фоне; `done` вызывается, если ответ получен.
pub fn check_daily(done: impl FnOnce() + Send + 'static) {
    let quiet = cfg!(debug_assertions) || std::env::var_os("RILUX_CAPTURE").is_some();
    if (quiet && testing().is_none()) || !Memo::load().due(now()) {
        return;
    }
    let _ = std::thread::Builder::new().name("update".into()).spawn(move || {
        clean();
        match latest() {
            Ok(_) => done(),
            Err(e) => eprintln!("{}", tf!("обновление: {e}", "update: {e}")),
        }
    });
}

// ───────────────────────────── ход обновления ─────────────────────────────

#[derive(Clone)]
pub enum State {
    Checking,
    Latest,
    Offer(Release),
    /// Доля скачанного; 1 — идёт установка.
    Loading(f32),
    /// Новая версия откроется, как только эта закроется.
    Restart,
    Failed(String),
}

pub struct Updater {
    state: Arc<Mutex<State>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    /// Умеет ли эта копия обновиться сама.
    pub can: bool,
}

impl Updater {
    /// Начинает с проверки.
    pub fn new(ctx: &egui::Context) -> Self {
        let mut u = Updater { state: Arc::new(Mutex::new(State::Checking)), stop: Arc::default(), worker: None, can: place().is_some() };
        u.work(ctx, |_, set| {
            set(match latest() {
                Ok(r) if newer(&r.version, NOW) => State::Offer(r),
                Ok(_) => State::Latest,
                Err(e) => State::Failed(e),
            });
        });
        u
    }

    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn installing(&self) -> bool {
        matches!(self.state(), State::Restart | State::Loading(1.0..))
    }

    fn work(&mut self, ctx: &egui::Context, f: impl FnOnce(&AtomicBool, &dyn Fn(State)) + Send + 'static) {
        let (state, stop, ctx) = (self.state.clone(), self.stop.clone(), ctx.clone());
        self.worker = Some(std::thread::spawn(move || {
            f(&stop, &|s| {
                *state.lock().unwrap() = s;
                ctx.request_repaint();
            });
        }));
    }

    /// `reopen` — снимок, который откроет новая версия.
    pub fn install(&mut self, ctx: &egui::Context, r: Release, reopen: Option<PathBuf>) {
        *self.state.lock().unwrap() = State::Loading(0.0);
        self.work(ctx, move |stop, set| {
            let res = apply(&r, stop, reopen.as_deref(), &|p| set(State::Loading(p)));
            set(match res {
                Ok(()) => State::Restart,
                Err(e) => State::Failed(e),
            });
        });
    }
}

impl Drop for Updater {
    /// Скачивание остановить, а начатую установку довести до конца.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if matches!(self.state(), State::Loading(_)) {
            if let Some(w) = self.worker.take() {
                let _ = w.join();
            }
        }
    }
}

/// «Что нового» без разметки: (заголовок ли, текст). Дальше списка файлов не читаем.
pub fn plain(notes: &str) -> Vec<(bool, String)> {
    // Описание выпуска двуязычное: сначала по-русски, потом по-английски.
    let (ru, en) = notes.split_once("### In English").unwrap_or((notes, notes));
    let notes = if crate::i18n::en() { en } else { ru };
    let mut list: Vec<(bool, String)> = vec![];
    // Продолжение абзаца: в описании строки перенесены вручную, а здесь перенос свой.
    let mut open = false;
    for l in notes.lines().take_while(|l| l.trim_end() != "---" && !l.starts_with("### Файлы")) {
        let t = unlink(l.trim()).replace("**", "").replace('`', "");
        if t.is_empty() {
            open = false;
        } else if t.starts_with('#') {
            list.push((true, t.trim_start_matches('#').trim().to_string()));
            open = false;
        } else if let Some(r) = t.strip_prefix("- ") {
            list.push((false, format!("•  {r}")));
            open = true;
        } else if let Some((_, last)) = list.last_mut().filter(|_| open) {
            *last += " ";
            *last += &t;
        } else {
            list.push((false, t));
            open = true;
        }
    }
    list
}

/// `[текст](адрес)` → `текст`.
fn unlink(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('[') {
        let link = rest[i..].find("](").and_then(|m| Some((i + m, i + m + rest[i + m..].find(')')?)));
        let Some((mid, end)) = link else { break };
        out += &rest[..i];
        out += &rest[i + 1..mid];
        rest = &rest[end + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("0.10.0", "0.9.9") && newer("v1.0", "0.9.9") && newer("0.4.1", "0.4.0"));
        assert!(!newer("0.4.0", "0.4.0") && !newer("0.3.9", "0.4.0") && !newer("0.5.0-beta", "0.4.0") && !newer("", "0.4.0"));
        assert!(numbers(NOW).is_some());
    }

    #[test]
    fn reminds_once_a_day() {
        let m = |checked, later, skip: &str| Memo { checked, latest: "0.5.0".into(), later, skip: skip.into() };
        assert!(m(0, 0, "").due(DAY) && m(10, 0, "").due(5) && !m(10, 0, "").due(DAY));
        assert_eq!(m(0, 0, "").news(9, "0.4.0").as_deref(), Some("0.5.0"));
        assert_eq!(m(0, 0, "").news(9, "0.5.0"), None);
        assert_eq!(m(0, 10, "").news(9, "0.4.0"), None);
        assert!(m(0, 10, "").news(10, "0.4.0").is_some());
        assert_eq!(m(0, 0, "0.5.0").news(9, "0.4.0"), None);
        assert!(m(0, 0, "0.4.9").news(9, "0.4.0").is_some());
        let one = m(7, 8, "0.4.9");
        assert_eq!(Memo::from_text(&one.to_text()), one);
        assert_eq!(Memo::from_text("мусор"), Memo::default());
    }

    #[test]
    fn github_answer() {
        let sum = "a".repeat(64);
        let json = |url: &str, digest: &str| {
            format!(r#"{{"tag_name":"v0.5.0","body":"Новое","assets":[{{"browser_download_url":"{url}","size":7,"digest":"{digest}"}}]}}"#)
        };
        let good = format!("{FILES}v0.5.0/Rilux-0.5.0{ASSET}");
        let r = parse(&json(&good, &format!("sha256:{sum}")), FILES).unwrap();
        assert_eq!((r.version.as_str(), r.file), ("0.5.0", Some((good.clone(), 7, sum.clone()))));
        // Чужой адрес и файл без контрольной суммы не берём.
        for (url, digest) in [(format!("https://example.com/x{ASSET}"), format!("sha256:{sum}")), (good, "".into())] {
            assert_eq!(parse(&json(&url, &digest), FILES).unwrap().file, None);
        }
        assert!(parse("{}", FILES).is_err() && parse("не json", FILES).is_err());
    }

    #[test]
    fn notes_without_markup() {
        let t = plain("**Видео.** См. [0.6.2](https://x) и [x]\n\n### Новое\n- Кнопка `V`\n  и меню\n\nКонец\n### Файлы\nнет");
        assert_eq!(t, [(false, "Видео. См. 0.6.2 и [x]".into()), (true, "Новое".into()), (false, "•  Кнопка V и меню".into()), (false, "Конец".into())]);
    }
}
