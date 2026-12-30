//! Печать в macOS (и Linux): листы собираются в PDF по макету из `layout`
//! и открываются в системном просмотрщике — там стандартный диалог печати (⌘P).

#![cfg(any(not(windows), test))]
// В Windows модуль собирается только ради тестов.
#![cfg_attr(windows, allow(dead_code))]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use image::RgbaImage;

use crate::edit::Xf;
use crate::layout::{self, Opts};

/// Лист A4 и поля, мм (те же, что в предпросмотре).
const SHEET: (f32, f32) = (210.0, 297.0);
const MARGIN: f32 = 4.0;
const DPI: f32 = 300.0;
const PT_PER_MM: f32 = 72.0 / 25.4;

/// Собирает PDF и возвращает число листов.
pub fn render(items: &[(PathBuf, Xf)], opts: &Opts, out: &Path, progress: &dyn Fn(String)) -> Result<usize, String> {
    let (sw, sh) = if opts.landscape { (SHEET.1, SHEET.0) } else { SHEET };
    let (pw, ph) = (sw - 2.0 * MARGIN, sh - 2.0 * MARGIN);
    let cells = layout::cells(pw, ph, opts);
    let pages = layout::pages(items.len(), cells.len(), opts.repeat);
    let px_per_mm = DPI / 25.4;

    let mut pdf = Pdf::new();
    let mut cached: Option<(usize, RgbaImage)> = None;
    for (pi, page) in pages.iter().enumerate() {
        progress(tf!("Подготовка: лист {} из {}…", "Preparing sheet {} of {}…", pi + 1, pages.len()));
        let mut content = String::new();
        let mut images = Vec::new();
        for &(img_i, cell_i) in page {
            if cached.as_ref().map(|c| c.0) != Some(img_i) {
                let (path, xf) = &items[img_i];
                let img = crate::loader::load_full(path).map_err(|e| format!("{}: {e}", path.display()))?;
                cached = Some((img_i, xf.apply(img)));
            }
            let img = &cached.as_ref().unwrap().1;
            let p = layout::place(img.width() as f32, img.height() as f32, cells[cell_i], opts.fit, opts.auto_rotate);
            let dw = (p.rect[2] * px_per_mm).round().max(1.0) as u32;
            let dh = (p.rect[3] * px_per_mm).round().max(1.0) as u32;
            let part = layout::prepare(img, &p, dw, dh);
            let id = pdf.add_image(&part)?;
            let name = format!("Im{}", images.len());
            let w = p.rect[2] * PT_PER_MM;
            let h = p.rect[3] * PT_PER_MM;
            let x = (MARGIN + p.rect[0]) * PT_PER_MM;
            let y = (sh - MARGIN - p.rect[1] - p.rect[3]) * PT_PER_MM; // ось Y в PDF — снизу вверх
            let _ = writeln!(content, "q {w:.3} 0 0 {h:.3} {x:.3} {y:.3} cm /{name} Do Q");
            images.push((name, id));
        }
        pdf.add_page(sw * PT_PER_MM, sh * PT_PER_MM, content.as_bytes(), &images);
    }
    std::fs::write(out, pdf.finish()).map_err(|e| e.to_string())?;
    Ok(pages.len())
}

/// Минимальный писатель PDF 1.4: страницы с JPEG-изображениями.
struct Pdf {
    /// Тела объектов; номер объекта = индекс + 1. 1 — каталог, 2 — дерево страниц.
    objects: Vec<Vec<u8>>,
    pages: Vec<usize>,
}

impl Pdf {
    fn new() -> Self {
        Pdf { objects: vec![Vec::new(), Vec::new()], pages: Vec::new() }
    }

    fn push(&mut self, body: Vec<u8>) -> usize {
        self.objects.push(body);
        self.objects.len()
    }

    fn stream(dict: &str, data: &[u8]) -> Vec<u8> {
        let mut v = format!("<< {dict} /Length {} >>\nstream\n", data.len()).into_bytes();
        v.extend_from_slice(data);
        v.extend_from_slice(b"\nendstream");
        v
    }

    fn add_image(&mut self, img: &RgbaImage) -> Result<usize, String> {
        // Прозрачность смешиваем с белым листом.
        let rgb = image::RgbImage::from_fn(img.width(), img.height(), |x, y| {
            let p = img.get_pixel(x, y).0;
            let a = p[3] as u32;
            let mix = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
            image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])])
        });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92)
            .encode_image(&rgb)
            .map_err(|e| e.to_string())?;
        let dict = format!(
            "/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode",
            img.width(),
            img.height()
        );
        Ok(self.push(Self::stream(&dict, &jpeg)))
    }

    fn add_page(&mut self, w: f32, h: f32, content: &[u8], images: &[(String, usize)]) {
        let contents = self.push(Self::stream("", content));
        let xobjects: String = images.iter().map(|(n, id)| format!("/{n} {id} 0 R ")).collect();
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.3} {h:.3}] /Resources << /XObject << {xobjects}>> >> /Contents {contents} 0 R >>"
        );
        let id = self.push(page.into_bytes());
        self.pages.push(id);
    }

    fn finish(mut self) -> Vec<u8> {
        self.objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
        let kids: String = self.pages.iter().map(|id| format!("{id} 0 R ")).collect();
        self.objects[1] = format!("<< /Type /Pages /Kids [{kids}] /Count {} >>", self.pages.len()).into_bytes();

        let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (i, body) in self.objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", self.objects.len() + 1);
        for o in offsets {
            let _ = write!(tail, "{o:010} 00000 n \n");
        }
        let _ = write!(
            tail,
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            self.objects.len() + 1
        );
        out.extend_from_slice(tail.as_bytes());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_structure() {
        let mut pdf = Pdf::new();
        let img = RgbaImage::from_pixel(4, 3, image::Rgba([255, 0, 0, 128]));
        let id = pdf.add_image(&img).unwrap();
        pdf.add_page(595.0, 842.0, b"q 10 0 0 10 0 0 cm /Im0 Do Q", &[("Im0".into(), id)]);
        let bytes = pdf.finish();
        assert!(bytes.starts_with(b"%PDF-1.4"));
        let find = |n: &[u8]| bytes.windows(n.len()).rposition(|w| w == n).unwrap();
        assert!(find(b"/Count 1") > 0);
        // Смещения в таблице xref указывают на начало объектов.
        let sx = find(b"startxref
") + 10;
        let xref_at: usize = std::str::from_utf8(&bytes[sx..]).unwrap().lines().next().unwrap().parse().unwrap();
        let tail = std::str::from_utf8(&bytes[xref_at..]).unwrap();
        assert!(tail.starts_with("xref") && tail.trim_end().ends_with("%%EOF"));
        let first: usize = tail.lines().nth(3).unwrap()[..10].parse().unwrap();
        assert!(bytes[first..].starts_with(b"1 0 obj"));
    }
}
