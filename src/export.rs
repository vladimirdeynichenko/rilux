//! Кодирование снимков: «Сохранить как», обрезка с перезаписью файла.
//! Цветовой профиль и EXIF переносятся в новый файл.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::{jpeg::JpegEncoder, png::PngEncoder, tiff::TiffEncoder, webp::WebPEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, Rgb, RgbImage};

use crate::edit::{self, Xf};
use crate::loader;

/// Качество JPEG при перезаписи файла обрезанным снимком.
const OVERWRITE_QUALITY: u8 = 95;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
}

impl Format {
    pub const ALL: [(Format, &'static str); 3] =
        [(Format::Jpeg, "JPEG"), (Format::Png, "PNG"), (Format::Webp, "WebP без потерь")];

    pub fn ext(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
            Format::Webp => "webp",
        }
    }

    pub fn parse(s: &str) -> Option<Format> {
        Self::ALL.iter().map(|f| f.0).find(|f| f.ext() == s)
    }

    /// Расширение файла подходит этому формату.
    pub fn accepts(self, ext: &str) -> bool {
        ext == self.ext() || (self == Format::Jpeg && matches!(ext, "jpeg" | "jpe" | "jfif"))
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Params {
    pub format: Format,
    pub quality: u8,
    pub size: [u32; 2],
    pub keep_meta: bool,
}

pub struct Source {
    pub img: DynamicImage,
    icc: Option<Vec<u8>>,
    exif: Option<Vec<u8>>,
    cropped: bool,
}

/// Читает снимок в полном качестве и применяет поворот вида и обрезку.
pub fn load(path: &Path, xf: Xf, crop: Option<[u32; 4]>) -> Result<Source, String> {
    let (img, icc) = loader::load_still(path)?;
    let mut img = xf.apply_dyn(img);
    if let Some([x, y, w, h]) = crop {
        let (iw, ih) = (img.width(), img.height());
        if x + w > iw || y + h > ih || w == 0 || h == 0 {
            return Err("файл изменился, обрежьте его ещё раз".into());
        }
        img = img.crop_imm(x, y, w, h);
    }
    Ok(Source { img, icc, exif: crate::meta::raw_exif(path), cropped: crop.is_some() })
}

/// Уменьшение без тёмной каймы на границе прозрачности.
fn resize(img: &DynamicImage, [w, h]: [u32; 2]) -> DynamicImage {
    let filter = image::imageops::FilterType::Lanczos3;
    if !has_alpha(img) {
        return img.resize_exact(w, h, filter);
    }
    let mut p = img.to_rgba16();
    for c in p.pixels_mut() {
        let a = c[3] as u32;
        for i in 0..3 {
            c[i] = (c[i] as u32 * a / 65535) as u16;
        }
    }
    let mut p = image::imageops::resize(&p, w, h, filter);
    for c in p.pixels_mut() {
        let a = c[3] as u32;
        for i in 0..3 {
            c[i] = (c[i] as u32 * 65535).checked_div(a).unwrap_or(0).min(65535) as u16;
        }
    }
    let p = DynamicImage::ImageRgba16(p);
    if is_deep(img) { p } else { DynamicImage::ImageRgba8(p.to_rgba8()) }
}

fn is_deep(img: &DynamicImage) -> bool {
    img.color().bytes_per_pixel() / img.color().channel_count() > 1
}

fn has_alpha(img: &DynamicImage) -> bool {
    match img {
        DynamicImage::ImageRgba8(i) => i.pixels().any(|p| p[3] < 255),
        i if i.color().has_alpha() => i.to_rgba16().pixels().any(|p| p[3] < 65535),
        _ => false,
    }
}

/// На белом фоне: в JPEG нет прозрачности.
fn flatten(img: &DynamicImage) -> DynamicImage {
    if !has_alpha(img) {
        return if img.color().has_color() { img.to_rgb8().into() } else { img.to_luma8().into() };
    }
    let src = img.to_rgba8();
    DynamicImage::ImageRgb8(RgbImage::from_fn(src.width(), src.height(), |x, y| {
        let p = src.get_pixel(x, y);
        let a = p[3] as u32;
        let f = |c: u8| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        Rgb([f(p[0]), f(p[1]), f(p[2])])
    }))
}

/// Профиль подходит, только если его цветовая модель совпадает с пикселями
/// (CMYK-профиль в RGB-файле исказил бы цвета).
fn matching_icc(icc: &Option<Vec<u8>>, img: &DynamicImage) -> Option<Vec<u8>> {
    let want: &[u8] = if img.color().has_color() { b"RGB " } else { b"GRAY" };
    icc.clone().filter(|p| p.get(16..20) == Some(want))
}

fn write<E: ImageEncoder>(mut enc: E, img: &DynamicImage, src: &Source, keep_meta: bool) -> Result<(), String> {
    if let Some(p) = matching_icc(&src.icc, img) {
        let _ = enc.set_icc_profile(p);
    }
    if keep_meta {
        let size = [img.width(), img.height()];
        if let Some(e) = src.exif.as_deref().and_then(|e| edit::clean_exif(e, size, src.cropped)) {
            let _ = enc.set_exif_metadata(e);
        }
    }
    let color: ExtendedColorType = img.color().into();
    enc.write_image(img.as_bytes(), img.width(), img.height(), color).map_err(|e| e.to_string())
}

/// Приводит к 8 бит на канал то, чего не понимает кодировщик.
fn to_8bit(img: DynamicImage) -> DynamicImage {
    match (is_deep(&img), img.color().has_alpha(), img.color().has_color()) {
        (false, ..) => img,
        (_, true, _) => img.to_rgba8().into(),
        (_, false, true) => img.to_rgb8().into(),
        (_, false, false) => img.to_luma8().into(),
    }
}

fn is_float(img: &DynamicImage) -> bool {
    matches!(img, DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_))
}

fn encode_as(src: &Source, img: DynamicImage, format: ImageFormat, quality: u8, keep_meta: bool) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    match format {
        ImageFormat::Jpeg => {
            if img.width().max(img.height()) > 65535 {
                return Err("JPEG не бывает больше 65535 точек по стороне".into());
            }
            write(JpegEncoder::new_with_quality(&mut out, quality), &flatten(&img), src, keep_meta)?
        }
        ImageFormat::WebP => {
            if img.width().max(img.height()) > 16383 {
                return Err("WebP не бывает больше 16383 точек по стороне".into());
            }
            write(WebPEncoder::new_lossless(&mut out), &to_8bit(img), src, keep_meta)?
        }
        ImageFormat::Png => {
            let img = if is_float(&img) { to_8bit(img) } else { img };
            write(PngEncoder::new(&mut out), &img, src, keep_meta)?
        }
        ImageFormat::Tiff => write(TiffEncoder::new(Cursor::new(&mut out)), &img, src, keep_meta)?,
        f => img.write_to(&mut Cursor::new(&mut out), f).map_err(|e| e.to_string())?,
    }
    Ok(out)
}

pub fn encode(src: &Source, p: &Params) -> Result<Vec<u8>, String> {
    let img = if p.size == [src.img.width(), src.img.height()] { src.img.clone() } else { resize(&src.img, p.size) };
    let format = match p.format {
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Png => ImageFormat::Png,
        Format::Webp => ImageFormat::WebP,
    };
    encode_as(src, img, format, p.quality, p.keep_meta)
}

/// Перезаписывает файл повёрнутым и обрезанным снимком в том же формате.
/// Возвращает прежнее содержимое файла — для отмены.
pub fn overwrite(path: &Path, xf: Xf, crop: Option<[u32; 4]>) -> Result<Vec<u8>, String> {
    let old = std::fs::read(path).map_err(|e| e.to_string())?;
    let format = image::guess_format(&old).or_else(|_| ImageFormat::from_path(path)).map_err(|e| e.to_string())?;
    let png = |d: image::ImageResult<image::codecs::png::PngDecoder<_>>| d.and_then(|d| d.is_apng()).unwrap_or(false);
    if format == ImageFormat::Png && png(image::codecs::png::PngDecoder::new(Cursor::new(&old))) {
        return Err("анимированный PNG не поддерживается".into());
    }
    let src = load(path, xf, crop)?;
    let out = encode_as(&src, src.img.clone(), format, OVERWRITE_QUALITY, true)?;
    edit::write_atomic(path, |tmp| std::fs::write(tmp, &out).map_err(|e| e.to_string()))?;
    Ok(old)
}

/// Свободное имя: «снимок.jpg», «снимок (2).jpg», …
pub fn unique(path: &Path) -> PathBuf {
    if !path.exists() {
        return path.to_path_buf();
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| path.with_file_name(format!("{stem} ({n}){ext}"))).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rilux-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn icc() -> Vec<u8> {
        let mut p = vec![0u8; 128];
        p[16..20].copy_from_slice(b"RGB ");
        p
    }

    fn sample() -> RgbaImage {
        RgbaImage::from_fn(40, 20, |x, y| Rgba([x as u8 * 6, y as u8 * 12, 77, 255]))
    }

    #[test]
    fn overwrite_crops_exact_pixels_and_returns_old_bytes() {
        let d = dir("ow");
        let p = d.join("a.png");
        sample().save(&p).unwrap();
        let before = std::fs::read(&p).unwrap();
        let old = overwrite(&p, Xf::default(), Some([5, 3, 10, 8])).unwrap();
        assert_eq!(old, before);
        let got = image::open(&p).unwrap().to_rgba8();
        assert_eq!(got, image::imageops::crop_imm(&sample(), 5, 3, 10, 8).to_image());
        // Рамка вне снимка файл не портит.
        let now = std::fs::read(&p).unwrap();
        assert!(overwrite(&p, Xf::default(), Some([5, 3, 100, 8])).is_err());
        assert_eq!(std::fs::read(&p).unwrap(), now);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn crop_is_applied_after_view_rotation() {
        let d = dir("rot");
        let p = d.join("a.png");
        sample().save(&p).unwrap();
        let xf = Xf { rot: 1, fx: false, fy: false };
        let s = load(&p, xf, Some([0, 0, 20, 5])).unwrap();
        let want = image::imageops::crop_imm(&image::imageops::rotate90(&sample()), 0, 0, 20, 5).to_image();
        assert_eq!(s.img.to_rgba8(), want);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn all_formats_keep_size_and_profile() {
        let src = Source { img: DynamicImage::ImageRgba8(sample()), icc: Some(icc()), exif: None, cropped: false };
        for (format, _) in Format::ALL {
            let p = Params { format, quality: 90, size: [20, 10], keep_meta: true };
            let bytes = encode(&src, &p).unwrap();
            let r = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().unwrap();
            let mut dec = r.into_decoder().unwrap();
            assert_eq!(image::ImageDecoder::dimensions(&dec), (20, 10), "{format:?}");
            assert_eq!(image::ImageDecoder::icc_profile(&mut dec).unwrap(), Some(icc()), "{format:?}");
        }
    }

    #[test]
    fn jpeg_gets_white_background_and_png_keeps_depth() {
        let clear = Source { img: RgbaImage::new(8, 8).into(), icc: None, exif: None, cropped: false };
        let p = Params { format: Format::Jpeg, quality: 95, size: [8, 8], keep_meta: false };
        let img = image::load_from_memory(&encode(&clear, &p).unwrap()).unwrap().to_rgb8();
        assert!(img.pixels().all(|p| p.0.iter().all(|c| *c > 250)));
        let deep = Source { img: DynamicImage::new_rgb16(8, 8), icc: None, exif: None, cropped: false };
        let p = Params { format: Format::Png, ..p };
        let img = image::load_from_memory(&encode(&deep, &p).unwrap()).unwrap();
        assert!(matches!(img, DynamicImage::ImageRgb16(_)));
    }

    #[test]
    fn unique_names() {
        let d = dir("uniq");
        let p = d.join("a.png");
        assert_eq!(unique(&p), p);
        std::fs::write(&p, b"").unwrap();
        std::fs::write(d.join("a (2).png"), b"").unwrap();
        assert_eq!(unique(&p), d.join("a (3).png"));
        let _ = std::fs::remove_dir_all(d);
    }
}
