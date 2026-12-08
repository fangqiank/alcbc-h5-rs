//! fastframe-theme 集成：应用调色板（16 标准色名）→ egui Visuals 映射。
//! 暗色基调取自 H5 夜空深蓝，强调色沿用绯红/暖金双系。

use egui::Color32;

#[derive(Clone, Debug, PartialEq)]
pub struct Colors {
    pub dark: bool,
    pub window: Color32,
    pub panel: Color32,
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_active: Color32,
    pub outline: Color32,
    pub card_line: Color32,
    pub text: Color32,
    pub secondary: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_hover: Color32,
    pub on_accent: Color32,
    pub live: Color32,
    pub live_soft: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub overlay: Color32,
    pub shadow: Color32,
}

// 调色板逐值取自 H5 styles.css :root 变量（暗/亮各一套），完全复制 alcbc-tauri 壳内 H5
pub const DARK: Colors = Colors {
    dark: true,
    // --bg:#211A15 --surface:#2B221C --ink:#F0E7DC --muted:#A8988A
    // --line:#3D322A --card-line:#4E3F33 --accent:#E08A5E --on-accent:#2B1408
    // --accent-soft:#3A2A21 --live:#A9C06B --live-soft:#2E3323 --danger:#E06A50
    window: Color32::from_rgb(0x21, 0x1A, 0x15),
    panel: Color32::from_rgb(0x21, 0x1A, 0x15),
    surface: Color32::from_rgb(0x2B, 0x22, 0x1C),
    surface_hover: Color32::from_rgb(0x3A, 0x2A, 0x21), // --accent-soft（card:active 同款）
    surface_active: Color32::from_rgb(0x3D, 0x32, 0x2A),
    outline: Color32::from_rgb(0x3D, 0x32, 0x2A), // --line
    card_line: Color32::from_rgb(0x4E, 0x3F, 0x33), // --card-line
    text: Color32::from_rgb(0xF0, 0xE7, 0xDC),
    secondary: Color32::from_rgb(0xA8, 0x98, 0x8A),
    dim: Color32::from_rgb(0x77, 0x6B, 0x5E),
    accent: Color32::from_rgb(0xE0, 0x8A, 0x5E),
    accent_soft: Color32::from_rgb(0x3A, 0x2A, 0x21),
    accent_hover: Color32::from_rgb(0xE8, 0x9A, 0x70),
    on_accent: Color32::from_rgb(0x2B, 0x14, 0x08),
    live: Color32::from_rgb(0xA9, 0xC0, 0x6B),
    live_soft: Color32::from_rgb(0x2E, 0x33, 0x23),
    danger: Color32::from_rgb(0xE0, 0x6A, 0x50),
    warning: Color32::from_rgb(0xD8, 0xB2, 0x64),
    overlay: Color32::from_black_alpha(170),
    shadow: Color32::from_black_alpha(110),
};

pub const LIGHT: Colors = Colors {
    dark: false,
    // --bg:#F5F0E1 --surface:#FFFDF7 --ink:#3A2E26 --muted:#8A7A6B
    // --line:#E8DFCB --card-line:#D6C4A4 --accent:#9A3412 --on-accent:#FFFFFF
    // --accent-soft:#F7E8DE --live:#6B7B3C --live-soft:#EDF0DF --danger:#9F1D1D
    window: Color32::from_rgb(0xF5, 0xF0, 0xE1),
    panel: Color32::from_rgb(0xF5, 0xF0, 0xE1),
    surface: Color32::from_rgb(0xFF, 0xFD, 0xF7),
    surface_hover: Color32::from_rgb(0xF7, 0xE8, 0xDE),
    surface_active: Color32::from_rgb(0xEF, 0xE0, 0xD2),
    outline: Color32::from_rgb(0xE8, 0xDF, 0xCB),
    card_line: Color32::from_rgb(0xD6, 0xC4, 0xA4),
    text: Color32::from_rgb(0x3A, 0x2E, 0x26),
    secondary: Color32::from_rgb(0x8A, 0x7A, 0x6B),
    dim: Color32::from_rgb(0xA5, 0x99, 0x8A),
    accent: Color32::from_rgb(0x9A, 0x34, 0x12),
    accent_soft: Color32::from_rgb(0xF7, 0xE8, 0xDE),
    accent_hover: Color32::from_rgb(0xAB, 0x3F, 0x18),
    on_accent: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    live: Color32::from_rgb(0x6B, 0x7B, 0x3C),
    live_soft: Color32::from_rgb(0xED, 0xF0, 0xDF),
    danger: Color32::from_rgb(0x9F, 0x1D, 0x1D),
    warning: Color32::from_rgb(0xB0, 0x8D, 0x3F),
    overlay: Color32::from_black_alpha(140),
    shadow: Color32::from_black_alpha(60),
};

impl Default for Colors {
    fn default() -> Self {
        DARK
    }
}

impl fastframe_theme::Palette for Colors {
    fn base(base: fastframe_theme::Base) -> Self {
        match base {
            fastframe_theme::Base::Dark => DARK,
            fastframe_theme::Base::Light => LIGHT,
        }
    }

    fn set(&mut self, name: &str, color: Color32) -> bool {
        match name {
            "window" => self.window = color,
            "panel" => self.panel = color,
            "surface" => self.surface = color,
            "surface_hover" => self.surface_hover = color,
            "surface_active" => self.surface_active = color,
            "outline" => self.outline = color,
            "card_line" => self.card_line = color,
            "accent_soft" => self.accent_soft = color,
            "live" => self.live = color,
            "live_soft" => self.live_soft = color,
            "text" => self.text = color,
            "secondary" => self.secondary = color,
            "dim" => self.dim = color,
            "accent" => self.accent = color,
            "accent_hover" => self.accent_hover = color,
            "on_accent" => self.on_accent = color,
            "danger" => self.danger = color,
            "warning" => self.warning = color,
            "overlay" => self.overlay = color,
            "shadow" => self.shadow = color,
            _ => return false,
        }
        true
    }
}

impl Colors {
    /// 当前 egui 主题对应的调色板
    #[must_use]
    pub fn of_theme(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    /// 映射到 egui Visuals（指定槽位；跟随系统时两个槽位各套各的）
    pub fn apply_of(&self, ctx: &egui::Context, theme: egui::Theme) {
        let mut v = if theme == egui::Theme::Dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = self.panel;
        v.window_fill = self.surface;
        v.extreme_bg_color = self.window;
        v.faint_bg_color = self.surface;
        v.window_stroke = egui::Stroke::new(1.0, self.outline);
        v.hyperlink_color = self.accent;
        v.warn_fg_color = self.warning;
        v.error_fg_color = self.danger;
        v.selection.bg_fill = self.accent.gamma_multiply(0.35);
        v.selection.stroke = egui::Stroke::new(1.0, self.accent);
        let w = &mut v.widgets;
        w.noninteractive.bg_fill = Color32::TRANSPARENT;
        w.noninteractive.fg_stroke = egui::Stroke::new(1.0, self.secondary);
        w.noninteractive.bg_stroke = egui::Stroke::new(0.5, self.outline);
        w.inactive.bg_fill = self.surface;
        w.inactive.weak_bg_fill = self.surface;
        w.inactive.fg_stroke = egui::Stroke::new(1.0, self.text);
        w.inactive.bg_stroke = egui::Stroke::new(0.5, self.outline);
        w.hovered.bg_fill = self.surface_hover;
        w.hovered.weak_bg_fill = self.surface_hover;
        w.hovered.fg_stroke = egui::Stroke::new(1.2, self.text);
        w.hovered.bg_stroke = egui::Stroke::new(1.0, self.accent);
        w.active.bg_fill = self.surface_active;
        w.active.weak_bg_fill = self.surface_active;
        w.active.fg_stroke = egui::Stroke::new(1.5, self.accent);
        w.active.bg_stroke = egui::Stroke::new(1.0, self.accent_hover);
        ctx.set_visuals_of(
            if self.dark {
                egui::Theme::Dark
            } else {
                egui::Theme::Light
            },
            v,
        );
    }
}
