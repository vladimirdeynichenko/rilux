//! Linux (и другие Unix, кроме macOS): один экземпляр через Unix-сокет,
//! «Показать в папке», тема и шрифт рабочего стола, прозрачность окна в X11.

#![cfg(all(unix, not(target_os = "macos")))]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};

use eframe::egui;

fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let user = std::env::var("USER").unwrap_or_default();
    dir.join(format!("rilux-{user}.sock"))
}

/// Если Rilux уже запущен, передаёт ему путь и возвращает `true`.
pub fn send_to_running(path: Option<&Path>) -> bool {
    let Ok(mut s) = UnixStream::connect(socket_path()) else { return false };
    // Путь может быть относительным к папке нового процесса — делаем абсолютным.
    let line = path
        .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    s.write_all(line.as_bytes()).and_then(|_| s.write_all(b"\n")).is_ok()
}

/// Принимает пути от последующих запусков.
pub fn serve_instance(ctx: Arc<OnceLock<egui::Context>>, tx: Sender<String>) {
    let path = socket_path();
    let _ = std::fs::remove_file(&path); // сокет мог остаться после сбоя
    let Ok(listener) = UnixListener::bind(&path) else { return };
    std::thread::Builder::new()
        .name("single-instance".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut line = String::new();
                if BufReader::new(stream).read_line(&mut line).is_ok() {
                    let _ = tx.send(line.trim_end_matches('\n').to_string());
                    if let Some(ctx) = ctx.get() {
                        ctx.request_repaint();
                    }
                }
            }
        })
        .ok();
}

/// Удаляет сокет при выходе.
pub fn stop_instance() {
    let _ = std::fs::remove_file(socket_path());
}

fn file_uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Показывает файл в файловом менеджере (Nautilus, Dolphin, Nemo…);
/// если тот не поддерживает FileManager1 — просто открывает папку.
pub fn reveal_in_file_manager(path: &Path) {
    let shown = Command::new("dbus-send")
        .args([
            "--session",
            "--print-reply",
            "--dest=org.freedesktop.FileManager1",
            "--type=method_call",
            "/org/freedesktop/FileManager1",
            "org.freedesktop.FileManager1.ShowItems",
        ])
        .arg(format!("array:string:{}", file_uri(path)))
        .arg("string:")
        .output()
        .is_ok_and(|o| o.status.success());
    if !shown {
        if let Some(dir) = path.parent() {
            open_url(&dir.to_string_lossy());
        }
    }
}

pub fn open_url(url: &str) {
    let _ = Command::new("xdg-open").arg(url).spawn();
}

/// Тёмная тема рабочего стола (GNOME, KDE и другие через gsettings).
pub fn system_is_dark() -> Option<bool> {
    let get = |key: &str| {
        Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", key])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase())
    };
    if let Some(v) = get("color-scheme") {
        if v.contains("dark") {
            return Some(true);
        }
        if v.contains("light") {
            return Some(false);
        }
    }
    get("gtk-theme").map(|v| v.contains("dark"))
}

/// Файл системного шрифта без засечек (через fontconfig).
pub fn ui_font_file() -> Option<PathBuf> {
    let out = Command::new("fc-match").args(["-f", "%{file}", "sans-serif:lang=ru"]).output().ok()?;
    let p = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    (p.is_file() && (ext == "ttf" || ext == "otf")).then_some(p)
}

/// Идентификатор окна X11 (0 — Wayland или нет окна: прозрачность недоступна).
pub fn x11_window_of(frame: &eframe::Frame) -> isize {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => h.window as isize,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get() as isize,
        _ => 0,
    }
}

/// Прозрачность окна через `_NET_WM_WINDOW_OPACITY` (нужен композитный менеджер).
pub fn set_window_opacity(window: isize, alpha: f32) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, PropMode};
    use x11rb::wrapper::ConnectionExt as _;

    static CONN: OnceLock<Option<(x11rb::rust_connection::RustConnection, u32)>> = OnceLock::new();
    if window == 0 {
        return;
    }
    let Some((conn, atom)) = CONN
        .get_or_init(|| {
            let (conn, _) = x11rb::connect(None).ok()?;
            let atom = conn.intern_atom(false, b"_NET_WM_WINDOW_OPACITY").ok()?.reply().ok()?.atom;
            Some((conn, atom))
        })
        .as_ref()
    else {
        return;
    };
    let win = window as u32;
    if alpha >= 0.999 {
        let _ = conn.delete_property(win, *atom);
    } else {
        let value = (alpha.clamp(0.05, 1.0) as f64 * u32::MAX as f64) as u32;
        let _ = conn.change_property32(PropMode::REPLACE, win, *atom, AtomEnum::CARDINAL, &[value]);
    }
    let _ = conn.flush();
}
