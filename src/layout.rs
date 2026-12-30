//! Раскладка снимков на печатном листе (общая для предпросмотра и печати).
//! Все размеры в миллиметрах относительно области печати.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Fit {
    /// Вписать целиком (поля по краям).
    Fit,
    /// Заполнить ячейку с обрезкой.
    Fill,
    /// Фотоформат заданного размера, мм (с обрезкой).
    Size(f32, f32),
}

impl Fit {
    pub fn all() -> [(Fit, &'static str); 6] {
        [
            (Fit::Fit, t!("Вписать", "Fit")),
            (Fit::Fill, t!("Заполнить", "Fill")),
            (Fit::Size(100.0, 150.0), "10×15"),
            (Fit::Size(130.0, 180.0), "13×18"),
            (Fit::Size(148.0, 210.0), "A5"),
            (Fit::Size(210.0, 297.0), "A4"),
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Opts {
    pub fit: Fit,
    pub per_sheet: usize,
    pub landscape: bool,
    pub auto_rotate: bool,
    pub repeat: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts { fit: Fit::Fit, per_sheet: 1, landscape: false, auto_rotate: true, repeat: false }
    }
}

pub const PER_SHEET: [usize; 5] = [1, 2, 4, 6, 9];
const GAP: f32 = 4.0;

/// Прямоугольник: x, y, ширина, высота.
pub type R = [f32; 4];

/// Ячейки на листе размером `pw × ph`.
pub fn cells(pw: f32, ph: f32, opts: &Opts) -> Vec<R> {
    let (cols, rows, cw, ch) = match opts.fit {
        Fit::Size(w, h) => {
            let count = |cw: f32, ch: f32| {
                let c = ((pw + GAP) / (cw + GAP)).floor().max(0.0) as usize;
                let r = ((ph + GAP) / (ch + GAP)).floor().max(0.0) as usize;
                (c, r)
            };
            let (a, b) = (count(w, h), count(h, w));
            if a.0 * a.1 == 0 && b.0 * b.1 == 0 {
                // Формат больше листа — уменьшаем до размера листа.
                let (s1, s2) = ((pw / w).min(ph / h), (pw / h).min(ph / w));
                if s1 >= s2 {
                    (1, 1, w * s1, h * s1)
                } else {
                    (1, 1, h * s2, w * s2)
                }
            } else if a.0 * a.1 >= b.0 * b.1 {
                (a.0, a.1, w, h)
            } else {
                (b.0, b.1, h, w)
            }
        }
        _ => {
            let (mut c, mut r) = match opts.per_sheet {
                0 | 1 => (1, 1),
                2 => (1, 2),
                3 | 4 => (2, 2),
                5 | 6 => (2, 3),
                _ => (3, 3),
            };
            if pw > ph {
                std::mem::swap(&mut c, &mut r);
            }
            let gap = if c * r > 1 { GAP } else { 0.0 };
            let cw = (pw - gap * (c - 1) as f32) / c as f32;
            let ch = (ph - gap * (r - 1) as f32) / r as f32;
            (c, r, cw, ch)
        }
    };
    let gap = if cols * rows > 1 { GAP } else { 0.0 };
    let tw = cols as f32 * cw + (cols.saturating_sub(1)) as f32 * gap;
    let th = rows as f32 * ch + (rows.saturating_sub(1)) as f32 * gap;
    let (x0, y0) = ((pw - tw) / 2.0, (ph - th) / 2.0);
    let mut out = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            out.push([x0 + c as f32 * (cw + gap), y0 + r as f32 * (ch + gap), cw, ch]);
        }
    }
    out
}

/// Распределение снимков по листам: для каждого листа — пары (снимок, ячейка).
pub fn pages(n_images: usize, n_cells: usize, repeat: bool) -> Vec<Vec<(usize, usize)>> {
    if n_images == 0 || n_cells == 0 {
        return Vec::new();
    }
    if repeat && n_images == 1 {
        return vec![(0..n_cells).map(|c| (0, c)).collect()];
    }
    (0..n_images)
        .collect::<Vec<_>>()
        .chunks(n_cells)
        .map(|ch| ch.iter().enumerate().map(|(c, &i)| (i, c)).collect())
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub struct Place {
    /// Где рисовать на листе.
    pub rect: R,
    /// Повернуть снимок на 90° по часовой перед печатью.
    pub rotate: bool,
    /// Видимая часть (u0, v0, u1, v1) уже повёрнутого снимка.
    pub crop: [f32; 4],
}

/// Размещение снимка `iw × ih` в ячейке.
pub fn place(iw: f32, ih: f32, cell: R, fit: Fit, auto_rotate: bool) -> Place {
    let [x, y, cw, ch] = cell;
    let rotate = auto_rotate && (iw - ih).abs() > 1.0 && (cw - ch).abs() > 0.5 && (iw > ih) != (cw > ch);
    let (ew, eh) = if rotate { (ih, iw) } else { (iw, ih) };
    let (ew, eh) = (ew.max(1.0), eh.max(1.0));
    if fit == Fit::Fit {
        let s = (cw / ew).min(ch / eh);
        let (w, h) = (ew * s, eh * s);
        Place { rect: [x + (cw - w) / 2.0, y + (ch - h) / 2.0, w, h], rotate, crop: [0.0, 0.0, 1.0, 1.0] }
    } else {
        let s = (cw / ew).max(ch / eh);
        let (vw, vh) = (cw / s / ew, ch / s / eh);
        let (u0, v0) = ((1.0 - vw) / 2.0, (1.0 - vh) / 2.0);
        Place { rect: cell, rotate, crop: [u0, v0, u0 + vw, v0 + vh] }
    }
}

/// Координаты в повёрнутом (rotate) снимке → координаты в исходном.
pub fn unrotate(rotate: bool, u: f32, v: f32) -> (f32, f32) {
    if rotate {
        (v, 1.0 - u)
    } else {
        (u, v)
    }
}

/// Поворот, обрезка и уменьшение до разрешения принтера.
pub fn prepare(img: &image::RgbaImage, p: &Place, dw: u32, dh: u32) -> image::RgbaImage {
    let rotated;
    let src = if p.rotate {
        rotated = image::imageops::rotate90(img);
        &rotated
    } else {
        img
    };
    let (w, h) = (src.width() as f32, src.height() as f32);
    let x0 = (p.crop[0] * w).floor().clamp(0.0, w - 1.0) as u32;
    let y0 = (p.crop[1] * h).floor().clamp(0.0, h - 1.0) as u32;
    let x1 = ((p.crop[2] * w).ceil() as u32).clamp(x0 + 1, src.width());
    let y1 = ((p.crop[3] * h).ceil() as u32).clamp(y0 + 1, src.height());
    let mut part = image::imageops::crop_imm(src, x0, y0, x1 - x0, y1 - y0).to_image();
    if part.width() > dw.max(1) * 3 / 2 || part.height() > dh.max(1) * 3 / 2 {
        part = image::imageops::resize(&part, dw.max(1), dh.max(1), image::imageops::FilterType::Triangle);
    }
    part
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photo_10x15_on_a4() {
        let o = Opts { fit: Fit::Size(100.0, 150.0), ..Default::default() };
        let c = cells(202.0, 289.0, &o);
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn grid_and_pages() {
        let o = Opts { per_sheet: 4, ..Default::default() };
        assert_eq!(cells(200.0, 280.0, &o).len(), 4);
        let p = pages(9, 4, false);
        assert_eq!(p.len(), 3);
        assert_eq!(p[2], vec![(8, 0)]);
        assert_eq!(pages(1, 4, true)[0].len(), 4);
    }

    #[test]
    fn fill_crops_center() {
        let p = place(300.0, 100.0, [0.0, 0.0, 100.0, 100.0], Fit::Fill, false);
        assert!((p.crop[0] - 1.0 / 3.0).abs() < 1e-4 && (p.crop[2] - 2.0 / 3.0).abs() < 1e-4);
        let p = place(300.0, 100.0, [0.0, 0.0, 100.0, 200.0], Fit::Fit, true);
        assert!(p.rotate);
    }
}
