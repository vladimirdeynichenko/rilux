//! Рисунок иконки приложения: скруглённый квадрат с градиентом, «горы» и «солнце».
//! Используется и в рантайме (иконка окна), и в build.rs (иконка exe).

/// RGBA-пиксели иконки размера `n`×`n` (со сглаживанием 4×4).
pub fn render(n: usize) -> Vec<u8> {
    const SS: usize = 4;
    let mut rgba = vec![0u8; n * n * 4];
    let unit = 64.0 / n as f32;
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0.0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let fx = (x as f32 + (sx as f32 + 0.5) / SS as f32) * unit;
                    let fy = (y as f32 + (sy as f32 + 0.5) / SS as f32) * unit;
                    if let Some(c) = sample(fx, fy) {
                        for k in 0..3 {
                            acc[k] += c[k];
                        }
                        acc[3] += 1.0;
                    }
                }
            }
            if acc[3] > 0.0 {
                let i = (y * n + x) * 4;
                for k in 0..3 {
                    rgba[i + k] = (acc[k] / acc[3]).round() as u8;
                }
                rgba[i + 3] = (acc[3] / (SS * SS) as f32 * 255.0).round() as u8;
            }
        }
    }
    rgba
}

/// Цвет в точке (координаты в сетке 64×64) или `None` за пределами иконки.
fn sample(fx: f32, fy: f32) -> Option<[f32; 3]> {
    let (cx, cy, half, r) = (32.0f32, 32.0f32, 29.0f32, 13.0f32);
    let qx = (fx - cx).abs() - (half - r);
    let qy = (fy - cy).abs() - (half - r);
    let d = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
    if d > 0.0 {
        return None;
    }
    let t = (fx + fy) / 128.0;
    let mut c = [64.0 + 86.0 * t, 118.0 - 34.0 * t, 255.0 - 10.0 * t];
    let sun = ((fx - 44.0).powi(2) + (fy - 21.0).powi(2)).sqrt() < 6.5;
    let m1 = inside_tri((fx, fy), (8.0, 52.0), (26.0, 27.0), (44.0, 52.0));
    let m2 = inside_tri((fx, fy), (30.0, 52.0), (43.0, 35.0), (57.0, 52.0));
    if sun || m1 || m2 {
        let a = if sun { 0.95 } else if m1 { 0.92 } else { 0.75 };
        for ch in &mut c {
            *ch += (255.0 - *ch) * a;
        }
    }
    Some(c)
}

fn inside_tri(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let s = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| (p.0 - r.0) * (q.1 - r.1) - (q.0 - r.0) * (p.1 - r.1);
    let (d1, d2, d3) = (s(p, a, b), s(p, b, c), s(p, c, a));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}
