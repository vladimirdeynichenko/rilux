//! Метаданные съёмки (EXIF): дата, камера, объектив, экспозиция, GPS.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use exif::{In, Tag, Value};

#[derive(Default, Clone)]
pub struct Meta {
    pub fields: Vec<(&'static str, String)>,
    pub gps: Option<(f64, f64)>,
}

/// Исходный блок EXIF (в формате TIFF) для переноса в новый файл.
pub fn raw_exif(path: &Path) -> Option<Vec<u8>> {
    // У TIFF этот «блок» — весь файл целиком.
    if matches!(crate::loader::ext_of(path).as_str(), "tif" | "tiff" | "dng" | "nef" | "arw" | "cr2") {
        return None;
    }
    let mut reader = BufReader::new(File::open(path).ok()?);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;
    Some(exif.buf().to_vec())
}

pub fn read(path: &Path) -> Meta {
    let Ok(file) = File::open(path) else { return Meta::default() };
    let mut reader = BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else { return Meta::default() };

    let get = |tag: Tag| -> Option<String> {
        let f = exif.get_field(tag, In::PRIMARY)?;
        let v = f.display_value().with_unit(&exif).to_string();
        let v = v.trim().trim_matches('"').trim().to_string();
        (!v.is_empty() && v != "0").then_some(v)
    };

    let mut fields = Vec::new();
    if let Some(v) = get(Tag::DateTimeOriginal).or_else(|| get(Tag::DateTime)) {
        fields.push(("Taken", v));
    }
    let camera = match (get(Tag::Make), get(Tag::Model)) {
        (Some(make), Some(model)) => {
            let brand = make.split_whitespace().next().unwrap_or("").to_lowercase();
            if model.to_lowercase().starts_with(&brand) {
                Some(model)
            } else {
                Some(format!("{make} {model}"))
            }
        }
        (a, b) => a.or(b),
    };
    if let Some(v) = camera {
        fields.push(("Camera", v));
    }
    if let Some(v) = get(Tag::LensModel) {
        fields.push(("Lens", v));
    }
    if let Some(v) = get(Tag::ExposureTime) {
        fields.push(("Exposure", v));
    }
    if let Some(v) = get(Tag::FNumber) {
        fields.push(("Aperture", v));
    }
    if let Some(v) = get(Tag::PhotographicSensitivity) {
        fields.push(("ISO", v));
    }
    if let Some(v) = get(Tag::FocalLength) {
        fields.push(("Focal length", v));
    }
    if let Some(v) = get(Tag::Software) {
        fields.push(("Software", v));
    }

    let coord = |tag: Tag, reftag: Tag| -> Option<f64> {
        let f = exif.get_field(tag, In::PRIMARY)?;
        let Value::Rational(ref v) = f.value else { return None };
        if v.len() < 3 {
            return None;
        }
        let d = v[0].to_f64() + v[1].to_f64() / 60.0 + v[2].to_f64() / 3600.0;
        let r = exif.get_field(reftag, In::PRIMARY).map(|f| f.display_value().to_string()).unwrap_or_default();
        Some(if r.contains('S') || r.contains('W') { -d } else { d })
    };
    let gps = coord(Tag::GPSLatitude, Tag::GPSLatitudeRef)
        .zip(coord(Tag::GPSLongitude, Tag::GPSLongitudeRef))
        .filter(|(a, b)| a.is_finite() && b.is_finite() && (*a != 0.0 || *b != 0.0));

    Meta { fields, gps }
}

/// Подпись поля на языке интерфейса: сами поля хранятся с английскими именами.
pub fn label(field: &'static str) -> &'static str {
    match field {
        "Taken" => t!("Дата съёмки", "Taken"),
        "Camera" => t!("Камера", "Camera"),
        "Lens" => t!("Объектив", "Lens"),
        "Exposure" => t!("Выдержка", "Exposure"),
        "Aperture" => t!("Диафрагма", "Aperture"),
        "Focal length" => t!("Фокусное", "Focal length"),
        "Software" => t!("Программа", "Software"),
        _ => field,
    }
}
