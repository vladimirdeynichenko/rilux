//! Палитры, визуальный стиль, системные шрифты и иконка окна.

use eframe::egui::{
    self, epaint::Shadow, vec2, Color32, FontData, FontDefinitions, FontFamily, Rounding, Stroke,
    Visuals,
};

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub stroke: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub hover: Color32,
    pub accent: Color32,
    pub shadow: Color32,
    pub panel: Color32,
    pub checker: Color32,
}

pub const DARK: Palette = Palette {
    canvas: Color32::from_rgb(17, 17, 19),
    surface: Color32::from_rgba_premultiplied(30, 31, 34, 240),
    surface_hover: Color32::from_rgba_premultiplied(44, 45, 50, 250),
    stroke: Color32::from_rgb(50, 51, 57),
    text: Color32::from_rgb(236, 236, 240),
    text_dim: Color32::from_rgb(148, 150, 160),
    hover: Color32::from_rgba_premultiplied(22, 22, 22, 22),
    accent: Color32::from_rgb(98, 142, 255),
    shadow: Color32::from_rgba_premultiplied(0, 0, 0, 120),
    panel: Color32::from_rgb(25, 26, 29),
    checker: Color32::from_rgb(62, 63, 68),
};

pub const LIGHT: Palette = Palette {
    canvas: Color32::from_rgb(241, 242, 245),
    surface: Color32::from_rgba_premultiplied(253, 253, 254, 245),
    surface_hover: Color32::from_rgba_premultiplied(238, 239, 243, 250),
    stroke: Color32::from_rgb(220, 221, 227),
    text: Color32::from_rgb(28, 28, 33),
    text_dim: Color32::from_rgb(108, 110, 120),
    hover: Color32::from_rgba_premultiplied(0, 0, 0, 14),
    accent: Color32::from_rgb(37, 99, 235),
    shadow: Color32::from_rgba_premultiplied(0, 0, 0, 40),
    panel: Color32::from_rgb(251, 251, 252),
    checker: Color32::from_rgb(255, 255, 255),
};

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

impl Palette {
    /// t = 0 → светлая, t = 1 → тёмная.
    pub fn blend(t: f32) -> Palette {
        let (a, b) = (LIGHT, DARK);
        Palette {
            canvas: lerp_color(a.canvas, b.canvas, t),
            surface: lerp_color(a.surface, b.surface, t),
            surface_hover: lerp_color(a.surface_hover, b.surface_hover, t),
            stroke: lerp_color(a.stroke, b.stroke, t),
            text: lerp_color(a.text, b.text, t),
            text_dim: lerp_color(a.text_dim, b.text_dim, t),
            hover: lerp_color(a.hover, b.hover, t),
            accent: lerp_color(a.accent, b.accent, t),
            shadow: lerp_color(a.shadow, b.shadow, t),
            panel: lerp_color(a.panel, b.panel, t),
            checker: lerp_color(a.checker, b.checker, t),
        }
    }
}

fn visuals(dark: bool) -> Visuals {
    let p = if dark { DARK } else { LIGHT };
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = p.canvas;
    v.window_fill = if dark { Color32::from_rgb(32, 33, 37) } else { Color32::WHITE };
    v.window_stroke = Stroke::new(1.0_f32, p.stroke);
    v.window_rounding = Rounding::same(10.0);
    v.menu_rounding = Rounding::same(10.0);
    v.window_shadow = Shadow { offset: vec2(0.0, 8.0), blur: 24.0, spread: 0.0, color: p.shadow };
    v.popup_shadow = Shadow { offset: vec2(0.0, 6.0), blur: 18.0, spread: 0.0, color: p.shadow };
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = p.accent;
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.rounding = Rounding::same(7.0);
    }
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.hovered.bg_fill = p.hover;
    v
}

pub fn install(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false));
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.spacing.menu_margin = egui::Margin::same(6.0);
        s.interaction.tooltip_delay = 0.35;
        // Подписи — не текст для копирования: иначе двойной клик или Ctrl+A
        // подсвечивают имя файла синим (путь копируется через Ctrl+Shift+C).
        s.interaction.selectable_labels = false;
        if let Some(f) = s.text_styles.get_mut(&egui::TextStyle::Body) {
            f.size = 14.0;
        }
        if let Some(f) = s.text_styles.get_mut(&egui::TextStyle::Button) {
            f.size = 14.0;
        }
    });
}

pub fn set_dark(ctx: &egui::Context, dark: bool) {
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if dark {
        egui::SystemTheme::Dark
    } else {
        egui::SystemTheme::Light
    }));
}

/// Подпись пункта «Показать в …» для текущей ОС.
pub fn reveal() -> &'static str {
    if cfg!(target_os = "macos") {
        t!("Показать в Finder", "Show in Finder")
    } else if cfg!(windows) {
        t!("Показать в проводнике", "Show in Explorer")
    } else {
        t!("Показать в папке", "Show in folder")
    }
}

/// Сочетания клавиш в подписях: в macOS — ⌘ и ⇧ вместо Ctrl и Shift.
pub fn keys(s: &str) -> String {
    if cfg!(target_os = "macos") {
        s.replace("Ctrl+Shift+", "⇧⌘").replace("Ctrl+", "⌘").replace("Shift+", "⇧").replace("(Del)", "(⌘⌫)")
    } else {
        s.to_string()
    }
}

/// Системный шрифт интерфейса и (в Windows) шрифт значков Segoe.
/// Возвращает `true`, если шрифт значков найден.
pub fn setup_fonts(ctx: &egui::Context) -> bool {
    let mut fonts = FontDefinitions::default();
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut icons = false;

    #[cfg(windows)]
    {
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let dir = std::path::Path::new(&windir).join("Fonts");
        if let Ok(bytes) = std::fs::read(dir.join("segoeui.ttf")) {
            fonts.font_data.insert("ui".into(), FontData::from_owned(bytes));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
        }
        for name in ["SegoeIcons.ttf", "segmdl2.ttf"] {
            if let Ok(bytes) = std::fs::read(dir.join(name)) {
                fonts.font_data.insert("icons".into(), FontData::from_owned(bytes));
                fonts.families.insert(FontFamily::Name("icons".into()), vec!["icons".into()]);
                icons = true;
                break;
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        // SF Pro (системный шрифт), запасной — Helvetica Neue.
        let candidates = [
            ("/System/Library/Fonts/SFNS.ttf", 0),
            ("/System/Library/Fonts/HelveticaNeue.ttc", 0),
            ("/System/Library/Fonts/Helvetica.ttc", 0),
        ];
        if let Some((bytes, index)) =
            candidates.iter().find_map(|(p, i)| std::fs::read(p).ok().map(|b| (b, *i)))
        {
            let mut data = FontData::from_owned(bytes);
            data.index = index;
            fonts.font_data.insert("ui".into(), data);
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
        }
        // Символы ⌘ ⇧ ⌫ и стрелки.
        if let Ok(bytes) = std::fs::read("/System/Library/Fonts/Apple Symbols.ttf") {
            fonts.font_data.insert("symbols".into(), FontData::from_owned(bytes));
            fonts.families.entry(FontFamily::Proportional).or_default().push("symbols".into());
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(bytes) = crate::linux::ui_font_file().and_then(|p| std::fs::read(p).ok()) {
        fonts.font_data.insert("ui".into(), FontData::from_owned(bytes));
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".into());
    }

    ctx.set_fonts(fonts);
    icons
}

/// Тёмная ли тема приложений в системе.
pub fn system_is_dark() -> bool {
    #[cfg(windows)]
    unsafe {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let mut value: u32 = 1;
        let mut size = std::mem::size_of::<u32>() as u32;
        let r = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        );
        if r.is_ok() {
            return value == 0;
        }
    }
    #[cfg(target_os = "macos")]
    return crate::macos::system_is_dark();
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(dark) = crate::linux::system_is_dark() {
        return dark;
    }
    #[allow(unreachable_code)]
    true
}

/// Иконка окна (та же картинка, что встроена в exe).
pub fn app_icon() -> egui::IconData {
    const N: usize = 64;
    egui::IconData { rgba: crate::icon_pixels::render(N), width: N as u32, height: N as u32 }
}
