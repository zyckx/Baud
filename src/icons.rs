use gpui::{Styled, Svg, px, rgb, svg};

pub const SIGNAL: &str = "M2 12h4l3-8 5 16 3-8h5";
pub const CABLE: &str = "M8 3v5m8-5v5M5 8h14v3a7 7 0 0 1-14 0V8Zm7 10v4";
pub const UNPLUG: &str = "M4 3l17 17M8 3v4m8-4v5M5 8h4m5 0h5v3l-.5 2M5 8v3a7 7 0 0 0 10 6m-3 1v4";
pub const SLIDERS: &str = "M3 6h4m4 0h10M3 18h10m4 0h4M3 12h12m4 0h2M7 6a2 2 0 1 0 4 0 2 2 0 1 0-4 0M15 12a2 2 0 1 0 4 0 2 2 0 1 0-4 0M13 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
#[cfg(not(target_family = "wasm"))]
pub const REFRESH: &str =
    "M20 4v6h-6m-10 10v-6h6M4 9a8.5 8.5 0 0 1 15.7-.5M20 15a8.5 8.5 0 0 1-15.7.5";
pub const CHEVRON: &str = "m6 9 6 6 6-6";
pub const TERMINAL: &str = "m4 5 7 7-7 7m9-1h8";
pub const REPEAT: &str =
    "M5 8a3 3 0 0 1 3-3h12m-3-3 3 3-3 3M19 16a3 3 0 0 1-3 3H4m3 3-3-3 3-3M5 8v3m14 2v3";
pub const DOWNLOAD: &str = "M12 3v12m-5-5 5 5 5-5M4 15v4q0 2 2 2h12q2 0 2-2v-4";
pub const CLOCK: &str = "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M12 7v5l4 2";
pub const FOLLOW: &str = "M12 3v13m-5-5 5 5 5-5M4 20h16";
pub const TRASH: &str =
    "M3 6h18M9 6V3h6v3M6 6l1 14a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-14m-8 4v7m4-7v7";
pub const SEND: &str = "M21 3 3 10l8 3 3 8L21 3Zm0 0L11 13";
pub const STOP: &str = "M6 5h12q1 0 1 1v12q0 1-1 1H6q-1 0-1-1V6q0-1 1-1Z";
pub const PLUS: &str = "M5 12h14M12 5v14";
pub const X: &str = "M5 5l14 14M19 5 5 19";
pub const CHECK: &str = "m4 12 5 5L20 6";
pub const BOLT: &str = "M14 2 4 14h7l-1 8 10-12h-7Z";
pub const MOON: &str = "M20.7 14A9 9 0 0 1 10 3.2 9 9 0 1 0 20.7 14Z";
pub const SUN: &str = "M7 12a5 5 0 1 0 10 0 5 5 0 1 0-10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5";
pub const CODE: &str = "m7 7-5 5 5 5m10-10 5 5-5 5M14 4l-4 16";
pub const COPY: &str =
    "M10 8h9q2 0 2 2v9q0 2-2 2h-9q-2 0-2-2v-9q0-2 2-2ZM4 16q-1 0-1-2V5q0-2 2-2h9q2 0 2 1";
pub const DOWN: &str = "M5 5 19 19m-12 0h12V7";
pub const UP: &str = "M5 19 19 5M7 5h12v12";

pub fn icon(path: &'static str, size: f32, color: u32) -> Svg {
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{path}" stroke="black" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg>"#
    );
    svg()
        .data(data.as_bytes())
        .size(px(size))
        .flex_shrink_0()
        .text_color(rgb(color))
}
