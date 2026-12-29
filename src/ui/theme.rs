use gpui::{App, Window, px, rgb, rgba};
use gpui_kit::component::{Theme, ThemeMode};

pub const MONO: &str = "IBM Plex Mono";
pub const SANS: &str = "Serial UI";
pub const TEAL: u32 = 0x007e70;
pub const TEAL_HOVER: u32 = 0x056b61;
pub const TERM: u32 = 0x101c2a;
pub const RULE: u32 = 0x2a3948;
pub const DIM: u32 = 0x96aabf;
pub const RX: u32 = 0x5cdbc5;
pub const TX: u32 = 0xffb779;
pub const INK: u32 = 0xe5edf6;

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub line: u32,
    pub input: u32,
    pub fg: u32,
    pub sub: u32,
    pub soft: u32,
    pub active: u32,
    pub wash: u32,
}

pub const LIGHT: Palette = Palette {
    bg: 0xeff3f7,
    surface: 0xffffff,
    line: 0xdbe3eb,
    input: 0xc4d0dc,
    fg: 0x152537,
    sub: 0x516579,
    soft: 0xf0f4f7,
    active: TEAL,
    wash: 0xe1f5f0,
};

pub const DARK: Palette = Palette {
    bg: 0x0c131d,
    surface: 0x172536,
    line: 0x304052,
    input: 0x425568,
    fg: 0xe2ebf4,
    sub: 0xa9bbce,
    soft: 0x26364a,
    active: RX,
    wash: 0x173f40,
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
        t.radius = px(7.);
        t.radius_lg = px(12.);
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
        t.primary = rgb(TEAL).into();
        t.primary_hover = rgb(TEAL_HOVER).into();
        t.primary_active = rgb(0x04594f).into();
        t.primary_foreground = rgb(0xffffff).into();
        t.button_primary = t.primary;
        t.button_primary_foreground = t.primary_foreground;
        t.button_primary_hover = t.primary_hover;
        t.button_primary_active = t.primary_active;
        t.button = rgb(p.surface).into();
        t.button_foreground = rgb(p.fg).into();
        t.button_hover = rgb(p.soft).into();
        t.ring = rgb(p.active).into();
        t.selection = rgba(0x1bab9955).into();
        t.popover = rgb(p.surface).into();
        t.popover_foreground = rgb(p.fg).into();
        t.list_hover = rgb(p.soft).into();
        t.list_active = rgb(p.wash).into();
        t.list_active_border = rgb(p.active).into();
    });
}

pub const SIDEBAR: f32 = 278.;

pub struct Layout {
    pub slim: bool,
    pub compact: bool,
    pub small: bool,
    pub gap: f32,
    pub main_width: f32,
}

pub fn layout(window: &Window) -> Layout {
    let size = window.viewport_size();
    let compact = size.width < px(900.);
    let slim = size.width < px(560.);
    let small = size.height < px(680.);
    let gap = if slim {
        9.
    } else if small {
        12.
    } else {
        16.
    };
    let main_width = size.width.as_f32()
        - if compact {
            gap * 2.
        } else {
            SIDEBAR + gap * 3.
        };
    Layout {
        slim,
        compact,
        small,
        gap,
        main_width,
    }
}
