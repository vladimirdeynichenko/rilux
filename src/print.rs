//! Печать через стандартный диалог Windows и GDI по макету из `layout`.

#![cfg(windows)]

use std::path::PathBuf;

use image::RgbaImage;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{AbortDoc, EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Controls::Dialogs::*;

use crate::edit::Xf;
use crate::layout::{self, Opts};

pub struct Job {
    pub items: Vec<(PathBuf, Xf)>,
    pub opts: Opts,
    pub title: String,
}

/// Показывает диалог печати и печатает задание.
/// `Ok(false)` — пользователь отменил печать.
pub fn print_job(job: &Job, owner: isize, progress: &dyn Fn(String)) -> Result<bool, String> {
    unsafe {
        // 1. Параметры принтера по умолчанию — чтобы задать ориентацию до показа диалога.
        let mut pd = PRINTDLGW {
            lStructSize: std::mem::size_of::<PRINTDLGW>() as u32,
            hwndOwner: HWND(owner as *mut _),
            Flags: PD_RETURNDEFAULT,
            ..Default::default()
        };
        if PrintDlgW(&mut pd).as_bool() && !pd.hDevMode.is_invalid() {
            set_orientation(pd.hDevMode, job.opts.landscape);
        }

        // 2. Диалог.
        pd.Flags = PD_RETURNDC | PD_NOSELECTION | PD_NOPAGENUMS | PD_USEDEVMODECOPIESANDCOLLATE;
        pd.nCopies = 1;
        let ok = PrintDlgW(&mut pd).as_bool();
        let free = |pd: &PRINTDLGW| {
            if !pd.hDevMode.is_invalid() {
                let _ = GlobalFree(pd.hDevMode);
            }
            if !pd.hDevNames.is_invalid() {
                let _ = GlobalFree(pd.hDevNames);
            }
        };
        if !ok {
            free(&pd);
            let err = CommDlgExtendedError();
            return if err.0 == 0 { Ok(false) } else { Err(tf!("ошибка диалога печати (код {:#x})", "print dialog error (code {:#x})", err.0)) };
        }
        free(&pd);
        let hdc = pd.hDC;
        if hdc.is_invalid() {
            return Err(t!("принтер не вернул контекст устройства", "the printer did not return a device context").into());
        }
        let result = print_to_dc(hdc, job, progress);
        let _ = DeleteDC(hdc);
        result.map(|_| true)
    }
}

unsafe fn set_orientation(h: HGLOBAL, landscape: bool) {
    let dm = GlobalLock(h) as *mut DEVMODEW;
    if dm.is_null() {
        return;
    }
    (*dm).dmFields |= DM_ORIENTATION;
    (*dm).Anonymous1.Anonymous1.dmOrientation = if landscape { 2 } else { 1 };
    let _ = GlobalUnlock(h);
}

unsafe fn print_to_dc(hdc: HDC, job: &Job, progress: &dyn Fn(String)) -> Result<(), String> {
    let name: Vec<u16> = job.title.encode_utf16().chain(Some(0)).collect();
    let di = DOCINFOW {
        cbSize: std::mem::size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(name.as_ptr()),
        ..Default::default()
    };
    if StartDocW(hdc, &di) <= 0 {
        return Err(t!("не удалось начать задание печати", "couldn't start the print job").into());
    }

    let (pw_px, ph_px) = (GetDeviceCaps(hdc, HORZRES), GetDeviceCaps(hdc, VERTRES));
    let (dpi_x, dpi_y) = (GetDeviceCaps(hdc, LOGPIXELSX).max(1), GetDeviceCaps(hdc, LOGPIXELSY).max(1));
    let mm_x = dpi_x as f32 / 25.4;
    let mm_y = dpi_y as f32 / 25.4;
    let (pw, ph) = (pw_px as f32 / mm_x, ph_px as f32 / mm_y);

    let cells = layout::cells(pw, ph, &job.opts);
    let pages = layout::pages(job.items.len(), cells.len(), job.opts.repeat);
    let total = pages.len();
    let mut cached: Option<(usize, RgbaImage)> = None;

    for (pi, page) in pages.iter().enumerate() {
        progress(tf!("Печать: лист {} из {total}…", "Printing sheet {} of {total}…", pi + 1));
        if StartPage(hdc) <= 0 {
            AbortDoc(hdc);
            return Err(t!("не удалось начать страницу", "couldn't start the page").into());
        }
        for &(img_i, cell_i) in page {
            if cached.as_ref().map(|c| c.0) != Some(img_i) {
                let (path, xf) = &job.items[img_i];
                let img = crate::loader::load_full(path).map_err(|e| format!("{}: {e}", path.display()));
                let img = match img {
                    Ok(i) => xf.apply(i),
                    Err(e) => {
                        AbortDoc(hdc);
                        return Err(e);
                    }
                };
                cached = Some((img_i, img));
            }
            let img = &cached.as_ref().unwrap().1;
            let p = layout::place(img.width() as f32, img.height() as f32, cells[cell_i], job.opts.fit, job.opts.auto_rotate);
            let dst = [
                (p.rect[0] * mm_x).round() as i32,
                (p.rect[1] * mm_y).round() as i32,
                (p.rect[2] * mm_x).round().max(1.0) as i32,
                (p.rect[3] * mm_y).round().max(1.0) as i32,
            ];
            let part = layout::prepare(img, &p, dst[2] as u32, dst[3] as u32);
            if !blit(hdc, &part, dst) {
                AbortDoc(hdc);
                return Err(t!("драйвер принтера не принял изображение", "the printer driver rejected the image").into());
            }
        }
        EndPage(hdc);
    }
    EndDoc(hdc);
    Ok(())
}

unsafe fn blit(hdc: HDC, img: &RgbaImage, dst: [i32; 4]) -> bool {
    // GDI ждёт BGRA; прозрачность смешиваем с белым листом.
    let mut bgra = Vec::with_capacity(img.as_raw().len());
    for p in img.pixels() {
        let a = p[3] as u32;
        let mix = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        bgra.extend_from_slice(&[mix(p[2]), mix(p[1]), mix(p[0]), 0]);
    }
    let (iw, ih) = (img.width() as i32, img.height() as i32);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: iw,
            biHeight: -ih, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    SetStretchBltMode(hdc, HALFTONE);
    let _ = SetBrushOrgEx(hdc, 0, 0, None);
    StretchDIBits(
        hdc,
        dst[0],
        dst[1],
        dst[2],
        dst[3],
        0,
        0,
        iw,
        ih,
        Some(bgra.as_ptr() as *const _),
        &bmi,
        DIB_RGB_COLORS,
        SRCCOPY,
    ) != 0
}
