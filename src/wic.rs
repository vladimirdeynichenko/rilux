//! Фолбэк через Windows Imaging Component: HEIC/HEIF, AVIF, JPEG XR, RAW-форматы
//! камер и всё остальное, для чего в системе установлены кодеки.

#![cfg(windows)]

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use image::RgbaImage;
use windows::core::{w, PCWSTR, PROPVARIANT};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

pub fn load(path: &Path) -> Result<RgbaImage, String> {
    unsafe { load_inner(path).map_err(|e| e.message()) }
}

/// ICC-профиль первого кадра (например, Display P3 у HEIC с iPhone).
pub fn icc(path: &Path) -> Option<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let decoder = factory
            .CreateDecoderFromFilename(PCWSTR(wide.as_ptr()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut ctx = [Some(factory.CreateColorContext().ok()?)];
        let mut n = 0;
        frame.GetColorContexts(&mut ctx, &mut n).ok()?;
        let ctx = ctx[0].as_ref().filter(|_| n > 0)?;
        if ctx.GetType().ok()? != WICColorContextProfile {
            return None;
        }
        let mut len = 0;
        let _ = ctx.GetProfileBytes(&mut [], &mut len);
        let mut buf = vec![0u8; len as usize];
        ctx.GetProfileBytes(&mut buf, &mut len).ok()?;
        (!buf.is_empty()).then_some(buf)
    }
}

unsafe fn load_inner(path: &Path) -> windows::core::Result<RgbaImage> {
    // Повторная инициализация в том же потоке безопасна (вернёт S_FALSE).
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);

    let factory: IWICImagingFactory =
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let decoder = factory.CreateDecoderFromFilename(
        PCWSTR(wide.as_ptr()),
        None,
        GENERIC_READ,
        WICDecodeMetadataCacheOnDemand,
    )?;
    let frame = decoder.GetFrame(0)?;
    let orientation = read_orientation(&frame).unwrap_or(1);

    let converter = factory.CreateFormatConverter()?;
    converter.Initialize(
        &frame,
        &GUID_WICPixelFormat32bppRGBA,
        WICBitmapDitherTypeNone,
        None,
        0.0,
        WICBitmapPaletteTypeMedianCut,
    )?;
    let (mut w, mut h) = (0u32, 0u32);
    converter.GetSize(&mut w, &mut h)?;
    let stride = w * 4;
    let mut buf = vec![0u8; stride as usize * h as usize];
    converter.CopyPixels(std::ptr::null(), stride, &mut buf)?;

    let img = RgbaImage::from_raw(w, h, buf)
        .ok_or_else(|| windows::core::Error::new(windows::core::HRESULT(-1), "bad buffer"))?;
    Ok(crate::loader::apply_exif_orientation(img, orientation))
}

unsafe fn read_orientation(frame: &IWICBitmapFrameDecode) -> Option<u8> {
    let reader = frame.GetMetadataQueryReader().ok()?;
    for query in [w!("/app1/ifd/{ushort=274}"), w!("/ifd/{ushort=274}"), w!("System.Photo.Orientation")] {
        let mut pv = PROPVARIANT::default();
        if reader.GetMetadataByName(query, &mut pv).is_ok() {
            if let Ok(v) = u32::try_from(&pv) {
                if (1..=8).contains(&v) {
                    return Some(v as u8);
                }
            }
        }
    }
    None
}
