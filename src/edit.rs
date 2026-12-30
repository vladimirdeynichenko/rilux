//! Поворот/отражение: преобразование вида и сохранение его в файл.
//!
//! Вид задаётся как D = S·Rʳ: сначала поворот на r четвертей по часовой,
//! затем отражения S (по горизонтали/вертикали) в экранных координатах.
//! Для JPEG сохраняем без перекодирования — правим только EXIF-ориентацию.

use std::path::Path;

use image::{DynamicImage, RgbaImage};

use crate::loader::ext_of;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Xf {
    pub rot: i32,
    pub fx: bool,
    pub fy: bool,
}

impl Xf {
    /// То же преобразование в виде Rʳ·Fᶠ (F — отражение по горизонтали).
    pub fn as_fr(&self) -> (bool, i32) {
        let r = self.rot;
        let (f, r) = match (self.fx, self.fy) {
            (false, false) => (false, r),
            (true, false) => (true, -r),
            (false, true) => (true, -(r + 2)),
            (true, true) => (false, r + 2),
        };
        (f, r.rem_euclid(4))
    }

    pub fn is_identity(&self) -> bool {
        self.as_fr() == (false, 0)
    }

    pub fn apply(&self, img: RgbaImage) -> RgbaImage {
        let mut img = crate::loader::rotate(img, self.rot);
        if self.fx {
            image::imageops::flip_horizontal_in_place(&mut img);
        }
        if self.fy {
            image::imageops::flip_vertical_in_place(&mut img);
        }
        img
    }

    pub fn apply_dyn(&self, img: DynamicImage) -> DynamicImage {
        let mut img = match self.rot.rem_euclid(4) {
            1 => img.rotate90(),
            2 => img.rotate180(),
            3 => img.rotate270(),
            _ => img,
        };
        if self.fx {
            img = img.fliph();
        }
        if self.fy {
            img = img.flipv();
        }
        img
    }

    /// Нормированные координаты на экране → координаты в исходной текстуре.
    pub fn src_uv(&self, mut u: f32, mut v: f32) -> (f32, f32) {
        if self.fx {
            u = 1.0 - u;
        }
        if self.fy {
            v = 1.0 - v;
        }
        for _ in 0..self.rot.rem_euclid(4) {
            (u, v) = (v, 1.0 - u);
        }
        (u, v)
    }
}

const EXIF_FR: [(bool, i32); 8] =
    [(false, 0), (true, 0), (false, 2), (true, 2), (true, 3), (false, 1), (true, 1), (false, 3)];

fn exif_to_fr(code: u16) -> (bool, i32) {
    EXIF_FR.get(code.wrapping_sub(1) as usize).copied().unwrap_or((false, 0))
}

fn fr_to_exif(f: bool, r: i32) -> u16 {
    let r = r.rem_euclid(4);
    EXIF_FR.iter().position(|&x| x == (f, r)).map(|i| i as u16 + 1).unwrap_or(1)
}

pub fn can_save(path: &Path) -> bool {
    matches!(
        ext_of(path).as_str(),
        "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "bmp" | "dib" | "tif" | "tiff" | "tga" | "qoi"
    )
}

/// Сохраняет преобразование вида в файл.
pub fn save(path: &Path, xf: Xf) -> Result<(), String> {
    match ext_of(path).as_str() {
        "jpg" | "jpeg" | "jpe" | "jfif" => save_jpeg(path, xf),
        "png" | "bmp" | "dib" | "tif" | "tiff" | "tga" | "qoi" => crate::export::overwrite(path, xf, None).map(|_| ()),
        _ => Err(t!("для этого формата сохранение поворота не поддерживается", "saving rotation is not supported for this format").into()),
    }
}

pub fn write_atomic(path: &Path, write: impl FnOnce(&Path) -> Result<(), String>) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".rilux-tmp");
    let tmp = std::path::PathBuf::from(tmp);
    match write(&tmp).and_then(|_| std::fs::rename(&tmp, path).map_err(|e| e.to_string())) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn save_jpeg(path: &Path, xf: Xf) -> Result<(), String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let cur = jpeg_orientation(&data).unwrap_or(1);
    let (f1, r1) = exif_to_fr(cur);
    let (f2, r2) = xf.as_fr();
    let code = fr_to_exif(f2 ^ f1, r2 + if f2 { -r1 } else { r1 });
    let out = jpeg_set_orientation(&data, code)?;
    write_atomic(path, |tmp| std::fs::write(tmp, &out).map_err(|e| e.to_string()))
}

// ───────────── разбор JPEG/EXIF ─────────────

/// (начало сегмента APP1, начало TIFF-данных, конец сегмента)
fn find_exif(data: &[u8]) -> Option<(usize, usize, usize)> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let m = data[i + 1];
        if m == 0xFF {
            i += 1;
            continue;
        }
        if m == 0xDA || m == 0xD9 {
            return None;
        }
        if (0xD0..=0xD7).contains(&m) || m == 0x01 {
            i += 2;
            continue;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        let end = i + 2 + len;
        if end > data.len() {
            return None;
        }
        if m == 0xE1 && len >= 8 && &data[i + 4..i + 10] == b"Exif\0\0" {
            return Some((i, i + 10, end));
        }
        i = end;
    }
    None
}

struct Tiff<'a> {
    d: &'a [u8],
    le: bool,
}

impl Tiff<'_> {
    fn new(d: &[u8]) -> Option<Tiff<'_>> {
        let le = match d.get(0..2)? {
            b"II" => true,
            b"MM" => false,
            _ => return None,
        };
        Some(Tiff { d, le })
    }
    fn u16(&self, o: usize) -> Option<u16> {
        let b = self.d.get(o..o + 2)?;
        Some(if self.le { u16::from_le_bytes([b[0], b[1]]) } else { u16::from_be_bytes([b[0], b[1]]) })
    }
    fn u32(&self, o: usize) -> Option<u32> {
        let b: [u8; 4] = self.d.get(o..o + 4)?.try_into().ok()?;
        Some(if self.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    }
    fn p16(&self, v: u16) -> [u8; 2] {
        if self.le { v.to_le_bytes() } else { v.to_be_bytes() }
    }
    fn p32(&self, v: u32) -> [u8; 4] {
        if self.le { v.to_le_bytes() } else { v.to_be_bytes() }
    }
    /// Смещения записей каталога.
    fn entries(&self, ifd: usize) -> Option<Vec<usize>> {
        let n = self.u16(ifd)? as usize;
        (ifd + 2 + 12 * n <= self.d.len()).then(|| (0..n).map(|k| ifd + 2 + 12 * k).collect())
    }
    /// Одиночное значение SHORT или LONG.
    fn value(&self, e: usize) -> Option<u32> {
        if self.u16(e + 2)? == 3 { self.u16(e + 8).map(u32::from) } else { self.u32(e + 8) }
    }
    /// (смещение IFD0, число записей, смещение записи ориентации)
    fn ifd0(&self) -> Option<(usize, usize, Option<usize>)> {
        let ifd = self.u32(4)? as usize;
        let n = self.u16(ifd)? as usize;
        let mut found = None;
        for k in 0..n {
            let e = ifd + 2 + 12 * k;
            if self.u16(e)? == 0x0112 {
                found = Some(e);
            }
        }
        Some((ifd, n, found))
    }
}

fn jpeg_orientation(data: &[u8]) -> Option<u16> {
    let (_, t0, end) = find_exif(data)?;
    let t = Tiff::new(&data[t0..end])?;
    let (_, _, e) = t.ifd0()?;
    t.u16(e? + 8).filter(|v| (1..=8).contains(v))
}

fn jpeg_set_orientation(data: &[u8], code: u16) -> Result<Vec<u8>, String> {
    if let Some((seg, t0, end)) = find_exif(data) {
        let t = Tiff::new(&data[t0..end]).ok_or(t!("повреждённый EXIF", "damaged EXIF data"))?;
        let (ifd, n, entry) = t.ifd0().ok_or(t!("повреждённый EXIF", "damaged EXIF data"))?;
        if let Some(e) = entry {
            // Тег есть — меняем значение на месте (тип SHORT, одно значение).
            let mut out = data.to_vec();
            let at = t0 + e;
            out[at + 2..at + 4].copy_from_slice(&t.p16(3));
            out[at + 4..at + 8].copy_from_slice(&t.p32(1));
            out[at + 8..at + 10].copy_from_slice(&t.p16(code));
            out[at + 10..at + 12].copy_from_slice(&[0, 0]);
            return Ok(out);
        }
        // Тега нет — дописываем новый IFD0 в конец блока TIFF.
        let tiff = &data[t0..end];
        let mut entries: Vec<[u8; 12]> = (0..n)
            .map(|k| tiff[ifd + 2 + 12 * k..ifd + 14 + 12 * k].try_into().unwrap())
            .collect();
        let mut ne = [0u8; 12];
        ne[0..2].copy_from_slice(&t.p16(0x0112));
        ne[2..4].copy_from_slice(&t.p16(3));
        ne[4..8].copy_from_slice(&t.p32(1));
        ne[8..10].copy_from_slice(&t.p16(code));
        entries.push(ne);
        entries.sort_by_key(|e| t.u16_of(e));
        let next = t.u32(ifd + 2 + 12 * n).unwrap_or(0);
        let mut new_tiff = tiff.to_vec();
        if new_tiff.len() % 2 == 1 {
            new_tiff.push(0);
        }
        let new_ifd = new_tiff.len() as u32;
        new_tiff.extend_from_slice(&t.p16(entries.len() as u16));
        for e in &entries {
            new_tiff.extend_from_slice(e);
        }
        new_tiff.extend_from_slice(&t.p32(next));
        let p = t.p32(new_ifd);
        new_tiff[4..8].copy_from_slice(&p);
        let seg_len = 2 + 6 + new_tiff.len();
        if seg_len > 0xFFFF {
            return Err(t!("EXIF слишком большой", "EXIF data is too large").into());
        }
        let mut out = Vec::with_capacity(data.len() + 32);
        out.extend_from_slice(&data[..seg]);
        out.extend_from_slice(&[0xFF, 0xE1]);
        out.extend_from_slice(&(seg_len as u16).to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&new_tiff);
        out.extend_from_slice(&data[end..]);
        return Ok(out);
    }

    // EXIF нет — вставляем минимальный блок после SOI (и после APP0/JFIF, если он первый).
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err(t!("файл не похож на JPEG", "this does not look like a JPEG file").into());
    }
    let mut at = 2;
    if data[2] == 0xFF && data[3] == 0xE0 && data.len() >= 6 {
        at = 4 + u16::from_be_bytes([data[4], data[5]]) as usize;
    }
    let mut seg = vec![0xFF, 0xE1, 0, 0];
    seg.extend_from_slice(b"Exif\0\0");
    seg.extend_from_slice(b"MM\0\x2A\0\0\0\x08");
    seg.extend_from_slice(&[0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1]);
    seg.extend_from_slice(&code.to_be_bytes());
    seg.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    let len = (seg.len() - 2) as u16;
    seg[2..4].copy_from_slice(&len.to_be_bytes());
    let mut out = Vec::with_capacity(data.len() + seg.len());
    out.extend_from_slice(&data[..at]);
    out.extend_from_slice(&seg);
    out.extend_from_slice(&data[at..]);
    Ok(out)
}

impl Tiff<'_> {
    fn u16_of(&self, e: &[u8; 12]) -> u16 {
        if self.le { u16::from_le_bytes([e[0], e[1]]) } else { u16::from_be_bytes([e[0], e[1]]) }
    }
}

/// Готовит EXIF (блок TIFF) для нового файла: снимок уже повёрнут, поэтому
/// ориентация обычная; встроенная миниатюра удаляется — на ней остался бы старый кадр.
/// После обрезки по той же причине затираются и данные производителя камеры.
pub fn clean_exif(tiff: &[u8], size: [u32; 2], cropped: bool) -> Option<Vec<u8>> {
    let t = Tiff::new(tiff)?;
    let (ifd, n, orientation) = t.ifd0()?;
    let mut set: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut wipe: Vec<(usize, usize)> = Vec::new();
    if let Some(e) = orientation {
        set.push((e + 2, t.p16(3).to_vec()));
        set.push((e + 4, t.p32(1).to_vec()));
        set.push((e + 8, t.p16(1).to_vec()));
    }
    let next_at = ifd + 2 + 12 * n;
    let next = t.u32(next_at).unwrap_or(0) as usize;
    if next != 0 {
        let (mut at, mut len) = (0, 0);
        for e in t.entries(next)? {
            match t.u16(e)? {
                0x0201 | 0x0111 => at = t.value(e)? as usize,
                0x0202 | 0x0117 => len = t.value(e)? as usize,
                _ => {}
            }
        }
        wipe.push((at, len));
        set.push((next_at, vec![0; 4]));
    }
    let sub = t.entries(ifd)?.into_iter().find(|&e| t.u16(e) == Some(0x8769));
    if let Some(sub) = sub.and_then(|e| t.u32(e + 8)) {
        for e in t.entries(sub as usize)? {
            match t.u16(e)? {
                0x927C if cropped => {
                    let len = t.u32(e + 4)? as usize;
                    wipe.push(if len > 4 { (t.u32(e + 8)? as usize, len) } else { (e + 8, 4) });
                }
                tag @ (0xA002 | 0xA003) => {
                    set.push((e + 2, t.p16(4).to_vec()));
                    set.push((e + 4, t.p32(1).to_vec()));
                    set.push((e + 8, t.p32(size[(tag - 0xA002) as usize]).to_vec()));
                }
                _ => {}
            }
        }
    }
    let mut out = tiff.to_vec();
    for (at, len) in wipe {
        // Не удалось найти, что стирать, — лучше остаться без EXIF, чем со старым кадром.
        out.get_mut(at..at.checked_add(len)?)?.fill(0);
    }
    for (at, v) in set {
        out.get_mut(at..at + v.len())?.copy_from_slice(&v);
    }
    // Больше в один сегмент JPEG не помещается.
    (out.len() < 65_000).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exif_roundtrip() {
        for code in 1..=8 {
            let (f, r) = exif_to_fr(code);
            assert_eq!(fr_to_exif(f, r), code);
        }
    }

    #[test]
    fn view_to_fr() {
        // Отражение по вертикали = отражение по горизонтали + поворот на 180°.
        assert_eq!(Xf { rot: 0, fx: false, fy: true }.as_fr(), (true, 2));
        assert!(Xf { rot: 2, fx: true, fy: true }.is_identity());
        assert!(!Xf { rot: 0, fx: true, fy: true }.is_identity());
    }

    #[test]
    fn insert_and_patch_orientation() {
        // Минимальный «JPEG»: SOI + EOI.
        let jpg = vec![0xFF, 0xD8, 0xFF, 0xD9];
        let a = jpeg_set_orientation(&jpg, 6).unwrap();
        assert_eq!(jpeg_orientation(&a), Some(6));
        let b = jpeg_set_orientation(&a, 3).unwrap();
        assert_eq!(jpeg_orientation(&b), Some(3));
        assert_eq!(a.len(), b.len());
    }

    #[test]
    fn src_uv_matches_pixels() {
        // Пиксель (0,0) после поворота на 90° по часовой оказывается справа сверху.
        let xf = Xf { rot: 1, fx: false, fy: false };
        let (u, v) = xf.src_uv(1.0, 0.0);
        assert!((u - 0.0).abs() < 1e-6 && (v - 0.0).abs() < 1e-6);
    }

    #[test]
    fn clean_exif_drops_thumbnail_and_orientation() {
        let mut t: Vec<u8> = b"II\x2A\0\x08\0\0\0".to_vec();
        let entry = |tag: u16, ty: u16, n: u32, v: u32| {
            let mut e = Vec::new();
            e.extend(tag.to_le_bytes());
            e.extend(ty.to_le_bytes());
            e.extend(n.to_le_bytes());
            e.extend(v.to_le_bytes());
            e
        };
        // IFD0: ориентация 6 и указатель на ExifIFD; IFD1: миниатюра.
        t.extend(2u16.to_le_bytes());
        t.extend(entry(0x0112, 3, 1, 6));
        t.extend(entry(0x8769, 4, 1, 68));
        t.extend(38u32.to_le_bytes());
        t.extend(2u16.to_le_bytes());
        t.extend(entry(0x0201, 4, 1, 98));
        t.extend(entry(0x0202, 4, 1, 5));
        t.extend(0u32.to_le_bytes());
        assert_eq!(t.len(), 68);
        t.extend(2u16.to_le_bytes());
        t.extend(entry(0x927C, 7, 5, 103));
        t.extend(entry(0xA002, 3, 1, 4000));
        t.extend(0u32.to_le_bytes());
        t.extend(b"THUMBMAKER");
        let c = clean_exif(&t, [100, 50], true).unwrap();
        let x = Tiff::new(&c).unwrap();
        assert_eq!(x.u16(18), Some(1));
        assert_eq!(x.u32(34), Some(0));
        assert_eq!(&c[98..108], &[0; 10]);
        assert_eq!(x.u32(68 + 2 + 12 + 8), Some(100));
        // Без обрезки данные камеры остаются.
        assert_eq!(&clean_exif(&t, [100, 50], false).unwrap()[98..108], b"\0\0\0\0\0MAKER");
    }
}
