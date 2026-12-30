//! Кодирование снимков: «Сохранить как», обрезка с перезаписью файла.
//! Цветовой профиль и EXIF переносятся в новый файл.
//! Цель — файл легче исходного: JPEG сжимает jpeg-encoder, PNG — oxipng, WebP — libwebp.

use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::codecs::{png::PngEncoder, tiff::TiffEncoder};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, Rgb, RgbImage};

use crate::edit::{self, Xf};
use crate::loader;

/// Качество JPEG при перезаписи, если исходное определить не удалось.
const OVERWRITE_QUALITY: u8 = 92;
const WEBP_MAX_SIDE: u32 = 16383;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
    WebpLossless,
}

impl Format {
    pub fn all() -> [(Format, &'static str); 4] {
        [
            (Format::Jpeg, "JPEG"),
            (Format::Png, "PNG"),
            (Format::Webp, "WebP"),
            (Format::WebpLossless, t!("WebP без потерь", "Lossless WebP")),
        ]
    }

    pub fn ext(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
            Format::Webp | Format::WebpLossless => "webp",
        }
    }

    /// Имя для файла настроек.
    pub fn key(self) -> &'static str {
        if self == Format::WebpLossless { "webp-lossless" } else { self.ext() }
    }

    pub fn parse(s: &str) -> Option<Format> {
        Self::all().iter().map(|f| f.0).find(|f| f.key() == s)
    }

    /// Есть ли у формата настройка качества.
    pub fn is_lossy(self) -> bool {
        matches!(self, Format::Jpeg | Format::Webp)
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
    /// Как сжат исходный JPEG.
    jpeg: Option<JpegInfo>,
    /// Исходный файл, если снимок не повёрнут и не обрезан.
    file: Option<(ImageFormat, Vec<u8>)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct JpegInfo {
    /// Качество по шкале libjpeg (приблизительно).
    pub quality: u8,
    /// Цвет записан с половинным разрешением (4:2:0).
    pub half_color: bool,
}

/// Оценивает качество JPEG по таблице квантования яркости.
pub fn jpeg_info(d: &[u8]) -> Option<JpegInfo> {
    /// Сумма стандартной таблицы яркости (качество 50).
    const STD_SUM: f32 = 3688.0;
    if !d.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let (mut quality, mut half_color) = (None, false);
    let mut at = 2;
    while at + 4 <= d.len() && d[at] == 0xFF {
        let (m, len) = (d[at + 1], u16::from_be_bytes([d[at + 2], d[at + 3]]) as usize);
        let seg = d.get(at + 4..at + 2 + len)?;
        match m {
            0xDB => {
                let mut s = seg;
                while let Some(&pt) = s.first() {
                    let n = if pt >> 4 == 0 { 64 } else { 128 };
                    let t = s.get(1..1 + n)?;
                    if pt & 15 == 0 {
                        let sum: u32 = if n == 64 {
                            t.iter().map(|&v| v as u32).sum()
                        } else {
                            t.chunks(2).map(|v| u16::from_be_bytes([v[0], v[1]]) as u32).sum()
                        };
                        let scale = sum as f32 / STD_SUM * 100.0;
                        let q = if scale <= 100.0 { (200.0 - scale) / 2.0 } else { 5000.0 / scale };
                        quality = Some(q.round().clamp(1.0, 100.0) as u8);
                    }
                    s = &s[1 + n..];
                }
            }
            0xC0..=0xC2 => half_color = seg.get(5) == Some(&3) && seg.get(7) == Some(&0x22),
            0xDA => break,
            _ => {}
        }
        at += 2 + len;
    }
    Some(JpegInfo { quality: quality?, half_color })
}

/// Читает снимок в полном качестве и применяет поворот вида и обрезку.
pub fn load(path: &Path, xf: Xf, crop: Option<[u32; 4]>) -> Result<Source, String> {
    let (img, icc) = loader::load_still(path)?;
    let mut img = xf.apply_dyn(img);
    if let Some([x, y, w, h]) = crop {
        let (iw, ih) = (img.width(), img.height());
        if x + w > iw || y + h > ih || w == 0 || h == 0 {
            return Err(t!("файл изменился, обрежьте его ещё раз", "the file has changed, crop it again").into());
        }
        img = img.crop_imm(x, y, w, h);
    }
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let jpeg = jpeg_info(&data);
    let head = &data[..data.len().min(4096)];
    let animated = [b"acTL", b"ANIM"].iter().any(|t| head.windows(4).any(|w| w == *t));
    let untouched = crop.is_none() && xf.is_identity() && !animated;
    let file = image::guess_format(&data).ok().filter(|_| untouched).map(|f| (f, data));
    Ok(Source { img, icc, exif: crate::meta::raw_exif(path), cropped: crop.is_some(), jpeg, file })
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
        ImageFormat::Jpeg => return encode_jpeg(src, &img, quality, keep_meta),
        ImageFormat::WebP => return encode_webp(src, to_8bit(img), None, keep_meta),
        ImageFormat::Png => {
            let img = if is_float(&img) { to_8bit(img) } else { img };
            write(PngEncoder::new(&mut out), &img, src, keep_meta)?;
            out = optimize_png(out, img.width() as u64 * img.height() as u64);
        }
        ImageFormat::Tiff => write(TiffEncoder::new(Cursor::new(&mut out)), &img, src, keep_meta)?,
        f => img.write_to(&mut Cursor::new(&mut out), f).map_err(|e| e.to_string())?,
    }
    Ok(out)
}

/// Прогрессивный JPEG с подобранными таблицами Хаффмана.
fn encode_jpeg(src: &Source, img: &DynamicImage, quality: u8, keep_meta: bool) -> Result<Vec<u8>, String> {
    use jpeg_encoder::{ChromaSubsamplingMethod, ColorType, Encoder, SamplingFactor};
    let (w, h) = (img.width(), img.height());
    let (Ok(jw), Ok(jh)) = (u16::try_from(w), u16::try_from(h)) else {
        return Err(t!("JPEG не бывает больше 65535 точек по стороне", "JPEG is limited to 65535 pixels per side").into());
    };
    let img = flatten(img);
    let mut out = Vec::new();
    let mut e = Encoder::new(&mut out, quality);
    e.set_progressive(true);
    e.set_optimized_huffman_tables(true);
    // Цвет, которого в исходнике уже нет в полном разрешении, не раздуваем.
    let half = quality < 90 || src.jpeg.is_some_and(|j| j.half_color);
    e.set_sampling_factor(if half { SamplingFactor::F_2_2 } else { SamplingFactor::F_1_1 });
    e.set_chroma_subsampling_method(ChromaSubsamplingMethod::Average);
    if keep_meta {
        if let Some(x) = src.exif.as_deref().and_then(|x| edit::clean_exif(x, [w, h], src.cropped)) {
            let _ = e.add_exif_metadata(&x);
        }
    }
    if let Some(p) = matching_icc(&src.icc, &img) {
        let _ = e.add_icc_profile(&p);
    }
    let color = if img.color().has_color() { ColorType::Rgb } else { ColorType::Luma };
    e.encode(img.as_bytes(), jw, jh, color).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Сжимает готовый PNG сильнее, не меняя ни одной точки.
fn optimize_png(png: Vec<u8>, pixels: u64) -> Vec<u8> {
    let mut o = oxipng::Options::from_preset(if pixels > 8_000_000 { 1 } else { 2 });
    o.timeout = Some(std::time::Duration::from_secs(5));
    match oxipng::optimize_from_memory(&png, &o) {
        Ok(p) if p.len() < png.len() => p,
        _ => png,
    }
}

/// WebP через libwebp, с профилем и EXIF. Без качества — без потерь.
fn encode_webp(src: &Source, img: DynamicImage, quality: Option<u8>, keep_meta: bool) -> Result<Vec<u8>, String> {
    let (w, h) = (img.width(), img.height());
    if w.max(h) > WEBP_MAX_SIDE {
        return Err(t!("WebP не бывает больше 16383 точек по стороне", "WebP is limited to 16383 pixels per side").into());
    }
    let alpha = has_alpha(&img);
    let mut cfg = webp::WebPConfig::new().map_err(|_| t!("WebP: сбой настройки", "WebP: setup failed"))?;
    cfg.lossless = quality.is_none() as i32;
    cfg.quality = quality.map_or(75.0, f32::from);
    cfg.method = if quality.is_some() { 5 } else { 4 };
    let bytes = if alpha {
        let i = img.to_rgba8();
        webp::Encoder::from_rgba(&i, w, h).encode_advanced(&cfg)
    } else {
        let i = img.to_rgb8();
        webp::Encoder::from_rgb(&i, w, h).encode_advanced(&cfg)
    };
    let bytes = bytes.map_err(|e| format!("WebP: {e:?}"))?.to_vec();
    // Пиксели всегда записаны в RGB, поэтому профиль сверяем с цветным снимком.
    let icc = src.icc.clone().filter(|p| p.get(16..20) == Some(&b"RGB "[..]));
    let exif = src.exif.as_deref().filter(|_| keep_meta).and_then(|e| edit::clean_exif(e, [w, h], src.cropped));
    if icc.is_none() && exif.is_none() {
        return Ok(bytes);
    }
    webp_with_meta(&bytes, [w, h], alpha, icc.as_deref(), exif.as_deref()).ok_or_else(|| t!("WebP: сбой записи", "WebP: encoding failed").into())
}

/// Пересобирает WebP в расширенный вид (VP8X): профиль, картинка, EXIF.
fn webp_with_meta(webp: &[u8], [w, h]: [u32; 2], alpha: bool, icc: Option<&[u8]>, exif: Option<&[u8]>) -> Option<Vec<u8>> {
    fn chunk(out: &mut Vec<u8>, id: &[u8], data: &[u8]) {
        out.extend(id);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
    }
    let flags = (icc.is_some() as u8) << 5 | (alpha as u8) << 4 | (exif.is_some() as u8) << 3;
    let mut head = vec![flags, 0, 0, 0];
    head.extend(&(w - 1).to_le_bytes()[..3]);
    head.extend(&(h - 1).to_le_bytes()[..3]);
    let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
    chunk(&mut out, b"VP8X", &head);
    if let Some(p) = icc {
        chunk(&mut out, b"ICCP", p);
    }
    let mut at = 12;
    while at + 8 <= webp.len() {
        let len = u32::from_le_bytes(webp[at + 4..at + 8].try_into().ok()?) as usize;
        let data = webp.get(at + 8..at + 8 + len)?;
        if matches!(&webp[at..at + 4], b"ALPH" | b"VP8 " | b"VP8L") {
            chunk(&mut out, &webp[at..at + 4], data);
        }
        at += 8 + len + len % 2;
    }
    if let Some(e) = exif {
        chunk(&mut out, b"EXIF", e);
    }
    let size = (out.len() - 8) as u32;
    out[4..8].copy_from_slice(&size.to_le_bytes());
    Some(out)
}

pub fn encode(src: &Source, p: &Params) -> Result<Vec<u8>, String> {
    let same_size = p.size == [src.img.width(), src.img.height()];
    let img = if same_size { src.img.clone() } else { resize(&src.img, p.size) };
    let format = match p.format {
        Format::Jpeg => ImageFormat::Jpeg,
        Format::Png => ImageFormat::Png,
        Format::Webp => ImageFormat::WebP,
        Format::WebpLossless => ImageFormat::WebP,
    };
    let out = if p.format == Format::Webp {
        encode_webp(src, img, Some(p.quality), p.keep_meta)?
    } else {
        encode_as(src, img, format, p.quality, p.keep_meta)?
    };
    // Снимок не менялся, а сжать лучше не вышло — исходный файл и легче, и точнее.
    if let Some((f, file)) = &src.file {
        if *f == format && same_size && p.keep_meta && file.len() <= out.len() {
            return Ok(file.clone());
        }
    }
    Ok(out)
}

/// Перезаписывает файл повёрнутым и обрезанным снимком в том же формате.
/// Возвращает прежнее содержимое файла — для отмены.
pub fn overwrite(path: &Path, xf: Xf, crop: Option<[u32; 4]>) -> Result<Vec<u8>, String> {
    let old = std::fs::read(path).map_err(|e| e.to_string())?;
    let format = image::guess_format(&old).or_else(|_| ImageFormat::from_path(path)).map_err(|e| e.to_string())?;
    let png = |d: image::ImageResult<image::codecs::png::PngDecoder<_>>| d.and_then(|d| d.is_apng()).unwrap_or(false);
    if format == ImageFormat::Png && png(image::codecs::png::PngDecoder::new(Cursor::new(&old))) {
        return Err(t!("анимированный PNG не поддерживается", "animated PNG is not supported").into());
    }
    let src = load(path, xf, crop)?;
    // Качество — как у исходного: выше только раздует файл.
    let quality = src.jpeg.map_or(OVERWRITE_QUALITY, |j| j.quality.clamp(75, 95));
    let out = encode_as(&src, src.img.clone(), format, quality, true)?;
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
        let src = Source { img: DynamicImage::ImageRgba8(sample()), icc: Some(icc()), exif: None, cropped: false, jpeg: None, file: None };
        for (format, _) in Format::all() {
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
        let clear = Source { img: RgbaImage::new(8, 8).into(), icc: None, exif: None, cropped: false, jpeg: None, file: None };
        let p = Params { format: Format::Jpeg, quality: 95, size: [8, 8], keep_meta: false };
        let img = image::load_from_memory(&encode(&clear, &p).unwrap()).unwrap().to_rgb8();
        assert!(img.pixels().all(|p| p.0.iter().all(|c| *c > 250)));
        let shades = image::ImageBuffer::from_fn(8, 8, |x, y| Rgb([(x * 7001 + y * 13) as u16, (y * 5003) as u16, 777]));
        let deep = Source { img: DynamicImage::ImageRgb16(shades), icc: None, exif: None, cropped: false, jpeg: None, file: None };
        let p = Params { format: Format::Png, ..p };
        let img = image::load_from_memory(&encode(&deep, &p).unwrap()).unwrap();
        assert!(matches!(img, DynamicImage::ImageRgb16(_)));
    }

    #[test]
    fn lossy_webp_is_smaller_and_keeps_alpha_and_exif() {
        // Шумный снимок: без потерь такие сжимаются плохо.
        let noisy = RgbaImage::from_fn(256, 256, |x, y| {
            let n = (x.wrapping_mul(7919) ^ y.wrapping_mul(104729)).wrapping_mul(2654435761) >> 27;
            Rgba([(x / 2) as u8 + n as u8, (y / 2) as u8 + n as u8, 90 + n as u8, if x < 64 { 0 } else { 255 }])
        });
        let mut exif = b"II\x2A\0\x08\0\0\0\x01\0".to_vec();
        exif.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        let src = Source { img: noisy.into(), icc: Some(icc()), exif: Some(exif), cropped: false, jpeg: None, file: None };
        let p = Params { format: Format::Webp, quality: 80, size: [256, 256], keep_meta: true };
        let small = encode(&src, &p).unwrap();
        let exact = encode(&src, &Params { format: Format::WebpLossless, ..p }).unwrap();
        assert!(small.len() * 2 < exact.len(), "{} {}", small.len(), exact.len());
        let mut dec = image::codecs::webp::WebPDecoder::new(Cursor::new(&small)).unwrap();
        // Снимок уже повёрнут, поэтому ориентация сброшена.
        let e = image::ImageDecoder::exif_metadata(&mut dec).unwrap().unwrap();
        assert_eq!(e[18], 1);
        let img = DynamicImage::from_decoder(dec).unwrap().to_rgba8();
        assert_eq!((img.get_pixel(10, 10)[3], img.get_pixel(200, 10)[3]), (0, 255));
        let lower = encode(&src, &Params { quality: 40, keep_meta: false, ..p }).unwrap();
        assert!(lower.len() < small.len());
    }

    #[test]
    fn resaving_never_grows_and_reads_jpeg_quality() {
        let d = dir("grow");
        let p = d.join("a.jpg");
        let img = RgbImage::from_fn(400, 300, |x, y| {
            let n = ((x * 31 + y * 17) ^ (x * y)) % 23;
            Rgb([(x / 2 + n) as u8, (y / 2 + n) as u8, (120 + n) as u8])
        });
        for q in [40u8, 75, 92] {
            let mut f = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, q).encode_image(&img).unwrap();
            std::fs::write(&p, &f).unwrap();
            let got = jpeg_info(&f).unwrap().quality;
            assert!(got.abs_diff(q) <= 2, "{q} {got}");
            let src = load(&p, Xf::default(), None).unwrap();
            for quality in [got, 100] {
                let out = encode(&src, &Params { format: Format::Jpeg, quality, size: [400, 300], keep_meta: true }).unwrap();
                assert!(out.len() <= f.len(), "{q} {quality}: {} {}", out.len(), f.len());
            }
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Замер на своих файлах: RILUX_BENCH=папка cargo test --release bench -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench() {
        for f in std::fs::read_dir(std::env::var("RILUX_BENCH").unwrap()).unwrap().flatten() {
            let src = load(&f.path(), Xf::default(), None).unwrap();
            let len = f.metadata().unwrap().len();
            println!("{:?} {len} {:?} {}x{}", f.file_name(), src.jpeg, src.img.width(), src.img.height());
            for (format, name) in Format::all() {
                for quality in if format.is_lossy() { vec![75, 82, 90] } else { vec![0] } {
                    let t = std::time::Instant::now();
                    let size = [src.img.width(), src.img.height()];
                    let n = encode(&src, &Params { format, quality, size, keep_meta: true }).unwrap().len();
                    println!("  {name} {quality}: {n} {:.0}% {:?}", n as f64 * 100.0 / len as f64, t.elapsed());
                }
            }
        }
    }

    #[test]
    fn jpeg_keeps_exif_and_resets_orientation() {
        let mut exif = b"II\x2A\0\x08\0\0\0\x01\0".to_vec();
        exif.extend([0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
        let src = Source { img: sample().into(), icc: None, exif: Some(exif), cropped: false, jpeg: None, file: None };
        let p = Params { format: Format::Jpeg, quality: 80, size: [40, 20], keep_meta: true };
        let read = |p: &Params| {
            let out = encode(&src, p).unwrap();
            let mut d = image::codecs::jpeg::JpegDecoder::new(Cursor::new(out)).unwrap();
            image::ImageDecoder::exif_metadata(&mut d).unwrap()
        };
        assert_eq!(read(&p).unwrap()[18], 1);
        assert!(read(&Params { keep_meta: false, ..p }).is_none());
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
