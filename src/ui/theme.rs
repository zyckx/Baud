use gpui::{App, px, rgb, rgba};
use gpui_kit::component::{Theme, ThemeMode};
use serial_core::Direction;

pub const MONO: &str = "IBM Plex Mono";
pub const SANS: &str = "Serial UI";
pub const BRAND: u32 = 0x2256e5;
pub const PANEL_RADIUS: f32 = 5.;
pub const CONTROL_RADIUS: f32 = 4.;
pub const MATCH_BG: u32 = 0xffdf91;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub terminal: u32,
    pub line: u32,
    pub input: u32,
    pub fg: u32,
    pub sub: u32,
    pub soft: u32,
    pub active: u32,
    pub wash: u32,
    pub green: u32,
    pub green_bg: u32,
    pub warning: u32,
    #[cfg(target_family = "wasm")]
    pub warning_bg: u32,
    pub error: u32,
}

impl Palette {
    pub fn direction(self, dir: Direction) -> (u32, u32) {
        match dir {
            Direction::Rx => (self.green, self.green_bg),
            Direction::Tx => (self.active, self.wash),
        }
    }
}

pub const LIGHT: Palette = Palette {
    bg: 0xf4f6f9,
    surface: 0xffffff,
    terminal: 0xffffff,
    line: 0xdfe5ec,
    input: 0xcdd6e2,
    fg: 0x172035,
    sub: 0x54657b,
    soft: 0xf6f8fb,
    active: BRAND,
    wash: 0xebf1ff,
    green: 0x087c65,
    green_bg: 0xe6f7f2,
    warning: 0x905306,
    #[cfg(target_family = "wasm")]
    warning_bg: 0xfff3db,
    error: 0xb6323c,
};

pub const DARK: Palette = Palette {
    bg: 0x0e1523,
    surface: 0x172133,
    terminal: 0x172133,
    line: 0x2c3a51,
    input: 0x394962,
    fg: 0xe6ecf7,
    sub: 0xb5c3d8,
    soft: 0x1c293d,
    active: 0x86a6ff,
    wash: 0x233a67,
    green: 0x53d8b5,
    green_bg: 0x153d3b,
    warning: 0xffc06f,
    #[cfg(target_family = "wasm")]
    warning_bg: 0x412f1c,
    error: 0xffa2aa,
};

pub fn palette(cx: &App) -> Palette {
    if Theme::global(cx).is_dark() {
        DARK
    } else {
        LIGHT
    }
}

pub fn apply_theme(dark: bool, cx: &mut App) {
    let p = if dark { DARK } else { LIGHT };
    Theme::change(
        if dark {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        },
        None,
        cx,
    );
    Theme::update(cx, |t| {
        t.font_family = SANS.into();
        t.mono_font_family = MONO.into();
        t.font_size = px(16.);
        t.mono_font_size = px(14.);
        t.radius = px(CONTROL_RADIUS);
        t.radius_lg = px(PANEL_RADIUS);
        t.sheet.margin_top = px(0.);
        t.notification.width = px(256.);
        t.notification.margins.top = px(5.);
        t.background = rgb(p.surface).into();
        t.foreground = rgb(p.fg).into();
        t.muted = rgb(p.soft).into();
        t.muted_foreground = rgb(p.sub).into();
        t.accent = rgb(p.wash).into();
        t.accent_foreground = rgb(p.active).into();
        t.input = rgb(p.input).into();
        t.border = rgb(p.line).into();
        t.primary = rgb(BRAND).into();
        t.primary_hover = rgb(0x1847cc).into();
        t.primary_active = rgb(0x163eac).into();
        t.primary_foreground = rgb(0xffffff).into();
        t.button_primary = t.primary;
        t.button_primary_foreground = t.primary_foreground;
        t.button_primary_hover = t.primary_hover;
        t.button_primary_active = t.primary_active;
        t.button = rgb(p.surface).into();
        t.button_foreground = rgb(p.fg).into();
        t.button_hover = rgb(p.soft).into();
        t.ring = rgb(p.active).into();
        t.selection = rgba(0x5383ff55).into();
        #[cfg(not(target_family = "wasm"))]
        {
            t.switch = rgb(0xa4b1c3).into();
            t.switch_thumb = rgb(0xffffff).into();
        }
        t.popover = rgb(p.surface).into();
        t.popover_foreground = rgb(p.fg).into();
        t.list_hover = rgb(p.soft).into();
        t.list_active = rgb(p.wash).into();
        t.list_active_border = rgb(p.active).into();
    });
}
