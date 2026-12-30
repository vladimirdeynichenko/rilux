//! Декодирование изображений.
//!
//! Порядок попыток: SVG (resvg) → крейт `image` (по содержимому файла) →
//! Windows Imaging Component (HEIC, AVIF, JXR, RAW и всё, для чего в системе
//! установлены кодеки).

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime};

use eframe::egui::ColorImage;
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::metadata::Orientation;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};

use crate::meta::{self, Meta};

pub const IMAGE_EXTS: &[&str] = &[
    "png", "apng", "jpg", "jpeg", "jpe", "jfif", "gif", "webp", "bmp", "dib", "tif", "tiff",
    "ico", "cur", "tga", "hdr", "exr", "pnm", "pbm", "pgm", "ppm", "pam", "dds", "qoi", "ff",
];
pub const SVG_EXTS: &[&str] = &["svg", "svgz"];
/// Форматы через системные кодеки: WIC в Windows, ImageIO (`sips`) в macOS.
pub const WIC_EXTS: &[&str] = &[
    "heic", "heif", "hif", "avif", "jxl", "jxr", "wdp", "hdp", "dng", "cr2", "cr3", "crw",
    "nef", "nrw", "arw", "srf", "sr2", "orf", "rw2", "raf", "pef", "srw", "raw", "rwl", "3fr",
    "erf", "kdc", "mrw", "x3f", "wmp",
];

const SVG_DISPLAY_SIDE: u32 = 2560;
const SVG_PRINT_SIDE: u32 = 4096;
const MAX_FRAMES: usize = 1500;
const MAX_ANIM_BYTES: usize = 1 << 30;

/// Гистограмма: R, G, B и яркость по 256 корзин.
pub type Histogram = Box<[[u32; 256]; 4]>;

pub struct Decoded {
    pub frames: Vec<(ColorImage, Duration)>,
    pub orig_size: [u32; 2],
    pub format: String,
    pub file_size: u64,
    pub modified: Option<SystemTime>,
    pub has_alpha: bool,
    pub hist: Histogram,
    pub meta: Meta,
}

fn es(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub fn is_supported(path: &Path) -> bool {
    let ext = ext_of(path);
    [IMAGE_EXTS, SVG_EXTS, WIC_EXTS].iter().any(|l| l.contains(&ext.as_str()))
}

pub fn all_exts() -> Vec<&'static str> {
    IMAGE_EXTS.iter().chain(SVG_EXTS).chain(WIC_EXTS).copied().collect()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey {
    Name,
    Modified,
    Size,
}

impl SortKey {
    pub fn as_str(self) -> &'static str {
        match self {
            SortKey::Name => "name",
            SortKey::Modified => "modified",
            SortKey::Size => "size",
        }
    }
    pub fn parse(s: &str) -> SortKey {
        match s {
            "modified" => SortKey::Modified,
            "size" => SortKey::Size,
            _ => SortKey::Name,
        }
    }
}

pub struct FileInfo {
    pub path: PathBuf,
    pub modified: SystemTime,
    pub size: u64,
}

/// Поддерживаемые файлы папки (без сортировки).
pub fn list_dir(dir: &Path) -> Vec<FileInfo> {
    std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let path = e.path();
                    if !is_supported(&path) {
                        return None;
                    }
                    let md = e.metadata().ok()?;
                    md.is_file().then(|| FileInfo {
                        path,
                        modified: md.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                        size: md.len(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn sort_files(files: &mut [FileInfo], key: SortKey, reverse: bool) {
    let name = |f: &FileInfo| f.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    files.sort_by(|a, b| {
        let ord = match key {
            SortKey::Name => natural_cmp(&name(a), &name(b)),
            SortKey::Modified => a.modified.cmp(&b.modified).then_with(|| natural_cmp(&name(a), &name(b))),
            SortKey::Size => a.size.cmp(&b.size).then_with(|| natural_cmp(&name(a), &name(b))),
        };
        if reverse {
            ord.reverse()
        } else {
            ord
        }
    });
}

pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = a.peek().copied().filter(char::is_ascii_digit) {
                    na.push(c);
                    a.next();
                }
                let mut nb = String::new();
                while let Some(c) = b.peek().copied().filter(char::is_ascii_digit) {
                    nb.push(c);
                    b.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb));
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            (Some(x), Some(y)) => {
                let ord = x.to_lowercase().cmp(y.to_lowercase());
                if ord != Ordering::Equal {
                    return ord;
                }
                a.next();
                b.next();
            }
        }
    }
}

/// Декодирует файл для показа: все кадры анимации, уменьшенные до `max_side`.
pub fn load(path: &Path, max_side: u32) -> Result<Decoded, String> {
    let md = std::fs::metadata(path).ok();
    let (frames, format) = decode(path, true, SVG_DISPLAY_SIDE.min(max_side))?;
    let (w, h) = frames[0].0.dimensions();
    let has_alpha = frames[0].0.pixels().any(|p| p[3] < 255);
    let hist = histogram(&frames[0].0);
    let frames = frames.into_iter().map(|(img, d)| (to_color_image(img, max_side), d)).collect();
    Ok(Decoded {
        frames,
        orig_size: [w, h],
        format,
        file_size: md.as_ref().map(|m| m.len()).unwrap_or(0),
        modified: md.and_then(|m| m.modified().ok()),
        has_alpha,
        hist,
        meta: meta::read(path),
    })
}

/// Задача пула: полная загрузка для показа (паника превращается в ошибку).
pub fn load_job(path: &Path, max_side: u32) -> Result<Decoded, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load(path, max_side)))
        .unwrap_or_else(|_| Err(t!("Сбой декодера", "The decoder failed").into()))
}

/// Задача пула: миниатюра со стороной до `size` (в Windows — сначала из кэша Проводника).
pub fn thumb_job(path: &Path, size: u32) -> Option<ColorImage> {
    #[cfg(windows)]
    if let Some(img) = crate::sysutil::shell_thumbnail(path, size as i32) {
        return Some(to_color_image(img, size));
    }
    let (mut frames, _) = decode(path, false, size.max(64)).ok()?;
    Some(to_color_image(frames.swap_remove(0).0, size))
}

fn histogram(img: &RgbaImage) -> Histogram {
    let mut h: Histogram = Box::new([[0u32; 256]; 4]);
    let n = (img.width() as usize) * (img.height() as usize);
    let step = (n / 2_000_000).max(1);
    for p in img.as_raw().chunks_exact(4).step_by(step) {
        if p[3] == 0 {
            continue;
        }
        let (r, g, b) = (p[0] as usize, p[1] as usize, p[2] as usize);
        h[0][r] += 1;
        h[1][g] += 1;
        h[2][b] += 1;
        h[3][(54 * r + 183 * g + 19 * b) >> 8] += 1;
    }
    h
}

/// Первый кадр в полном разрешении (для печати).
pub fn load_full(path: &Path) -> Result<RgbaImage, String> {
    let (mut frames, _) = decode(path, false, SVG_PRINT_SIDE)?;
    Ok(frames.swap_remove(0).0)
}

type Frames = Vec<(RgbaImage, Duration)>;

fn decode(path: &Path, animated: bool, svg_side: u32) -> Result<(Frames, String), String> {
    let ext = ext_of(path);
    if SVG_EXTS.contains(&ext.as_str()) {
        return Ok((vec![(render_svg(path, svg_side)?, Duration::ZERO)], "SVG".into()));
    }
    match decode_with_image(path, animated) {
        Ok(r) => Ok(r),
        Err(err) => {
            #[cfg(windows)]
            if let Ok(img) = crate::wic::load(path) {
                let name = if ext.is_empty() { "WIC".to_string() } else { ext.to_uppercase() };
                return Ok((vec![(img, Duration::ZERO)], name));
            }
            #[cfg(target_os = "macos")]
            if let Ok(img) = crate::macos::sips_load(path) {
                return Ok((vec![(img, Duration::ZERO)], ext.to_uppercase()));
            }
            Err(err)
        }
    }
}

fn format_name(f: ImageFormat) -> String {
    match f {
        ImageFormat::OpenExr => "EXR".into(),
        ImageFormat::Farbfeld => "Farbfeld".into(),
        other => format!("{other:?}").to_uppercase(),
    }
}

fn decode_with_image(path: &Path, animated: bool) -> Result<(Frames, String), String> {
    let mut reader = ImageReader::open(path).map_err(es)?.with_guessed_format().map_err(es)?;
    reader.no_limits();
    let format = reader.format().ok_or_else(|| t!("Неизвестный формат файла", "Unknown file format").to_string())?;
    let name = format_name(format);

    if animated {
        if let Ok(Some(frames)) = try_animation(path, format) {
            if frames.len() > 1 {
                return Ok((frames, name));
            }
        }
    }

    Ok((vec![(still(reader)?.0.into_rgba8(), Duration::ZERO)], name))
}

/// Первый кадр в исходной глубине цвета (с учётом EXIF-ориентации) и его ICC-профиль.
fn still(reader: ImageReader<BufReader<File>>) -> Result<(DynamicImage, Option<Vec<u8>>), String> {
    let mut decoder = reader.into_decoder().map_err(es)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let icc = decoder.icc_profile().ok().flatten();
    let mut img = DynamicImage::from_decoder(decoder).map_err(es)?;
    img.apply_orientation(orientation);
    Ok((img, icc))
}

/// Снимок для сохранения в другой файл: полная глубина цвета и ICC-профиль.
pub fn load_still(path: &Path) -> Result<(DynamicImage, Option<Vec<u8>>), String> {
    if SVG_EXTS.contains(&ext_of(path).as_str()) {
        return Ok((render_svg(path, SVG_DISPLAY_SIDE)?.into(), None));
    }
    let open = || -> Result<_, String> {
        let mut r = ImageReader::open(path).map_err(es)?.with_guessed_format().map_err(es)?;
        r.no_limits();
        still(r)
    };
    match open() {
        Ok(r) => Ok(r),
        Err(err) => {
            #[cfg(windows)]
            if let Ok(img) = crate::wic::load(path) {
                return Ok((img.into(), crate::wic::icc(path)));
            }
            #[cfg(target_os = "macos")]
            if let Ok(r) = crate::macos::sips(path, load_still) {
                return Ok(r);
            }
            Err(err)
        }
    }
}

fn try_animation(path: &Path, format: ImageFormat) -> Result<Option<Frames>, String> {
    let open = || -> Result<BufReader<File>, String> { Ok(BufReader::new(File::open(path).map_err(es)?)) };
    let frames = match format {
        ImageFormat::Gif => GifDecoder::new(open()?).map_err(es)?.into_frames(),
        ImageFormat::WebP => {
            let d = WebPDecoder::new(open()?).map_err(es)?;
            if !d.has_animation() {
                return Ok(None);
            }
            d.into_frames()
        }
        ImageFormat::Png => {
            let d = PngDecoder::new(open()?).map_err(es)?;
            if !d.is_apng().map_err(es)? {
                return Ok(None);
            }
            d.apng().map_err(es)?.into_frames()
        }
        _ => return Ok(None),
    };

    let mut out = Vec::new();
    let mut bytes = 0usize;
    for frame in frames.take(MAX_FRAMES) {
        let Ok(frame) = frame else { break };
        let (num, den) = frame.delay().numer_denom_ms();
        let ms = if den == 0 { 100 } else { num / den };
        // Как в браузерах: слишком короткие задержки считаются за 100 мс.
        let ms = if ms <= 10 { 100 } else { ms };
        let buf = frame.into_buffer();
        bytes += buf.as_raw().len();
        out.push((buf, Duration::from_millis(ms as u64)));
        if bytes > MAX_ANIM_BYTES {
            break;
        }
    }
    Ok(if out.is_empty() { None } else { Some(out) })
}

fn to_color_image(img: RgbaImage, max_side: u32) -> ColorImage {
    let (w, h) = img.dimensions();
    let img = if w.max(h) > max_side {
        let s = max_side as f32 / w.max(h) as f32;
        let nw = ((w as f32 * s).round() as u32).max(1);
        let nh = ((h as f32 * s).round() as u32).max(1);
        image::imageops::thumbnail(&img, nw, nh)
    } else {
        img
    };
    ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw())
}

fn fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
    .clone()
}

fn render_svg(path: &Path, long_side: u32) -> Result<RgbaImage, String> {
    use resvg::{tiny_skia, usvg};
    let data = std::fs::read(path).map_err(es)?;
    let mut opt = usvg::Options::default();
    opt.resources_dir = path.parent().map(Path::to_path_buf);
    opt.fontdb = fontdb();
    let tree = usvg::Tree::from_data(&data, &opt).map_err(es)?;
    let size = tree.size();
    let scale = long_side as f32 / size.width().max(size.height()).max(1.0);
    let w = ((size.width() * scale).ceil() as u32).max(1);
    let h = ((size.height() * scale).ceil() as u32).max(1);
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or(t!("Слишком большой SVG", "The SVG is too large"))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    let mut out = RgbaImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(pixmap.pixels()) {
        let c = src.demultiply();
        *dst = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Ok(out)
}

/// Поворот на `steps` четвертей оборота по часовой стрелке.
pub fn rotate(img: RgbaImage, steps: i32) -> RgbaImage {
    match steps.rem_euclid(4) {
        1 => image::imageops::rotate90(&img),
        2 => image::imageops::rotate180(&img),
        3 => image::imageops::rotate270(&img),
        _ => img,
    }
}

/// Применяет EXIF-ориентацию (значения 1–8).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn apply_exif_orientation(img: RgbaImage, value: u8) -> RgbaImage {
    match Orientation::from_exif(value) {
        Some(o) if o != Orientation::NoTransforms => {
            let mut d = DynamicImage::ImageRgba8(img);
            d.apply_orientation(o);
            d.into_rgba8()
        }
        _ => img,
    }
}
