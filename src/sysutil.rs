//! Интеграция с Windows: корзина, прозрачность окна, фокус, единственный
//! экземпляр (именованный канал), миниатюры из кэша Проводника.

#![cfg(windows)]

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, OnceLock};

use eframe::egui;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HWND, SIZE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_INBOUND;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES,
    PIPE_WAIT,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHFileOperationW, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW, SIIGBF_BIGGERSIZEOK,
    SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, GetLayeredWindowAttributes, GetWindowLongPtrW, IsIconic, SetForegroundWindow,
    SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindow, ASFW_ANY, GWL_EXSTYLE, LWA_ALPHA,
    SW_RESTORE, WS_EX_LAYERED, LAYERED_WINDOW_ATTRIBUTES_FLAGS,
};

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// Перемещает файлы в корзину.
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 {
        Err(tf!("код {r:#x}", "code {r:#x}"))
    } else if op.fAnyOperationsAborted.as_bool() {
        Err(t!("операция прервана", "the operation was interrupted").into())
    } else {
        Ok(())
    }
}

/// Прозрачность всего окна (1.0 — непрозрачное).
pub fn set_window_opacity(hwnd: isize, alpha: f32) {
    if hwnd == 0 {
        return;
    }
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let layered = WS_EX_LAYERED.0 as isize;
        if alpha >= 0.999 {
            if ex & layered != 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !layered);
            }
        } else {
            let a = (alpha.clamp(0.1, 1.0) * 255.0).round() as u8;
            // winit переписывает расширенный стиль при смене состояния окна —
            // проверяем каждый кадр и восстанавливаем только при расхождении.
            let (mut key, mut cur, mut flags) = (COLORREF(0), 0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
            let ok = ex & layered != 0
                && GetLayeredWindowAttributes(hwnd, Some(&mut key), Some(&mut cur), Some(&mut flags)).is_ok()
                && flags.contains(LWA_ALPHA)
                && cur == a;
            if !ok {
                if ex & layered == 0 {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | layered);
                }
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), a, LWA_ALPHA);
            }
        }
    }
}

pub fn focus_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    let hwnd = HWND(hwnd as *mut _);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

fn pipe_name() -> String {
    let user: String = std::env::var("USERNAME")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect();
    format!(r"\\.\pipe\Rilux-single-instance-{user}")
}

/// Если Rilux уже запущен, передаёт ему путь и возвращает `true`.
pub fn send_to_running(path: Option<&Path>) -> bool {
    for _ in 0..5 {
        match OpenOptions::new().write(true).open(pipe_name()) {
            Ok(mut f) => {
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                let msg = path
                    .map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()))
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let _ = f.write_all(msg.as_bytes());
                return true;
            }
            // ERROR_PIPE_BUSY: сервер между подключениями — пробуем ещё раз.
            Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(std::time::Duration::from_millis(40)),
            Err(_) => return false,
        }
    }
    false
}

/// `true`, если это первый экземпляр (мьютекс живёт до конца процесса).
pub fn acquire_instance() -> bool {
    let pipe = pipe_name();
    let base = pipe.rsplit('\\').next().unwrap_or("Rilux");
    let name = wide(std::ffi::OsStr::new(&format!("Local\\{base}")));
    unsafe {
        match CreateMutexW(None, false, PCWSTR(name.as_ptr())) {
            Ok(_h) => GetLastError() != ERROR_ALREADY_EXISTS,
            Err(_) => true,
        }
    }
}

/// Передаёт путь уже запущенному экземпляру, ожидая его готовности до `wait`.
pub fn send_with_retry(path: Option<&Path>, wait: std::time::Duration) -> bool {
    let t0 = std::time::Instant::now();
    loop {
        if send_to_running(path) {
            return true;
        }
        if t0.elapsed() > wait {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
    }
}

/// Принимает пути от повторно запущенных экземпляров.
pub fn serve_instance(ctx: Arc<OnceLock<egui::Context>>, tx: mpsc::Sender<String>) {
    let _ = std::thread::Builder::new().name("single-instance".into()).spawn(move || loop {
        let name = wide(std::ffi::OsStr::new(&pipe_name()));
        let h = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_INBOUND,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                0,
                64 * 1024,
                0,
                None,
            )
        };
        if h.is_invalid() {
            return;
        }
        // Ошибка ERROR_PIPE_CONNECTED тоже означает подключение — читаем в любом случае.
        let _ = unsafe { ConnectNamedPipe(h, None) };
        let mut f = unsafe { File::from_raw_handle(h.0 as _) };
        let mut s = String::new();
        let _ = f.read_to_string(&mut s);
        drop(f);
        if tx.send(s).is_err() {
            return;
        }
        if let Some(ctx) = ctx.get() {
            ctx.request_repaint();
        }
    });
}

/// Миниатюра из кэша Проводника (быстро, для всех форматов с обработчиком).
pub fn shell_thumbnail(path: &Path, size: i32) -> Option<image::RgbaImage> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let w = wide(path.as_os_str());
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None).ok()?;
        let hbmp = factory
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let obj = HGDIOBJ(hbmp.0);
        let mut bm = BITMAP::default();
        let got = GetObjectW(obj, std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut _ as *mut _));
        let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
        if got == 0 || w <= 0 || h <= 0 {
            let _ = DeleteObject(obj);
            return None;
        }
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let hdc = GetDC(None);
        let lines = GetDIBits(hdc, hbmp, 0, h as u32, Some(buf.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, hdc);
        let _ = DeleteObject(obj);
        if lines == 0 {
            return None;
        }
        // BGRA с предумноженной альфой → RGBA без предумножения.
        let no_alpha = buf.chunks_exact(4).all(|p| p[3] == 0);
        for p in buf.chunks_exact_mut(4) {
            let a = if no_alpha { 255 } else { p[3] };
            let un = |c: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
            let (r, g, b) = (un(p[2]), un(p[1]), un(p[0]));
            p.copy_from_slice(&[r, g, b, a]);
        }
        image::RgbaImage::from_raw(w as u32, h as u32, buf)
    }
}

pub fn reveal_in_explorer(path: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}
