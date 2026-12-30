//! macOS: прозрачность окна, корзина, Finder, открытие файлов из Finder
//! (Apple Event «открыть документ») и чтение форматов через системный `sips`.

#![cfg(target_os = "macos")]

use std::ffi::{c_char, CStr};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui;
use image::RgbaImage;
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{msg_send, sel};

/// `NSWindow` по `NSView` из raw-window-handle (0 — нет окна).
pub fn window_of(frame: &eframe::Frame) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(RawWindowHandle::AppKit(h)) = frame.window_handle().map(|h| h.as_raw()) else { return 0 };
    let view = h.ns_view.as_ptr() as *mut AnyObject;
    unsafe {
        let win: *mut AnyObject = msg_send![view, window];
        win as isize
    }
}

/// Прозрачность окна целиком (вызывать из главного потока).
pub fn set_window_opacity(window: isize, alpha: f32) {
    if window == 0 {
        return;
    }
    let win = window as *mut AnyObject;
    unsafe {
        let _: () = msg_send![win, setAlphaValue: alpha.clamp(0.05, 1.0) as f64];
    }
}

/// Переносит файлы в Корзину (Finder → «Вернуть» недоступно, зато без запроса
/// на управление Finder).
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut ctx = trash::TrashContext::default();
    ctx.set_delete_method(DeleteMethod::NsFileManager);
    ctx.delete_all(paths).map_err(|e| e.to_string())
}

pub fn reveal_in_finder(path: &Path) {
    let _ = Command::new("open").arg("-R").arg(path).spawn();
}

pub fn open_url(url: &str) {
    let _ = Command::new("open").arg(url).spawn();
}

/// Тёмное оформление macOS.
pub fn system_is_dark() -> bool {
    Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("dark"))
        .unwrap_or(false)
}

/// HEIC, AVIF, RAW и прочее, что понимает ImageIO: конвертируем через `sips` в PNG.
pub fn sips_load(path: &Path) -> Result<RgbaImage, String> {
    sips(path, |png| image::open(png).map(|i| i.to_rgba8()).map_err(|e| e.to_string()))
}

/// Конвертирует файл во временный PNG и передаёт его `read`.
pub fn sips<T>(path: &Path, read: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out = std::env::temp_dir().join(format!("rilux-{}-{n}.png", std::process::id()));
    let status = Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output()
        .map_err(|e| format!("sips: {e}"))?;
    let res = if status.status.success() {
        read(&out)
    } else {
        Err(t!("формат не поддерживается", "the format is not supported").into())
    };
    let _ = std::fs::remove_file(&out);
    res
}

// ── Открытие файлов из Finder ───────────────────────────────────────────────
//
// Finder не передаёт путь в argv, а шлёт уже запущенной (или только что
// запущенной) программе Apple Event. AppKit доставляет его делегату приложения
// как `application:openURLs:`. Делегат создаёт winit, поэтому метод
// добавляется в NSObject до создания цикла событий — делегат его наследует.

struct Inbox {
    tx: Mutex<Sender<String>>,
    ctx: Arc<OnceLock<egui::Context>>,
}

static INBOX: OnceLock<Inbox> = OnceLock::new();

unsafe extern "C-unwind" fn open_urls(_this: *mut AnyObject, _cmd: Sel, _app: *mut AnyObject, urls: *mut AnyObject) {
    let Some(inbox) = INBOX.get() else { return };
    if urls.is_null() {
        return;
    }
    let count: usize = msg_send![urls, count];
    for i in 0..count {
        let url: *mut AnyObject = msg_send![urls, objectAtIndex: i];
        if url.is_null() {
            continue;
        }
        let path: *mut AnyObject = msg_send![url, path];
        if path.is_null() {
            continue;
        }
        let s: *const c_char = msg_send![path, UTF8String];
        if s.is_null() {
            continue;
        }
        let s = CStr::from_ptr(s).to_string_lossy().into_owned();
        if let Ok(tx) = inbox.tx.lock() {
            let _ = tx.send(s);
        }
    }
    if let Some(ctx) = inbox.ctx.get() {
        ctx.request_repaint();
    }
}

/// Подписывается на «открыть документ». Вызывать до `eframe::run_native`.
pub fn install_open_handler(ctx: Arc<OnceLock<egui::Context>>, tx: Sender<String>) {
    if INBOX.set(Inbox { tx: Mutex::new(tx), ctx }).is_err() {
        return;
    }
    let Some(cls) = AnyClass::get(c"NSObject") else { return };
    let sel = sel!(application:openURLs:);
    type Handler = unsafe extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject);
    unsafe {
        let imp: objc2::runtime::Imp = std::mem::transmute::<Handler, objc2::runtime::Imp>(open_urls);
        objc2::ffi::class_addMethod(
            cls as *const AnyClass as *mut AnyClass,
            sel,
            imp,
            c"v@:@@".as_ptr(),
        );
    }
}
