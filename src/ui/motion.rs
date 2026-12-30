use gpui::{App, IntoElement, RenderOnce, Window, div, prelude::*, px, rgb};
use std::time::Instant;

pub fn configure(enabled: bool, cx: &mut App) {
    #[cfg(windows)]
    let enabled = {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut system = 1i32;
        // SPI_GETCLIENTAREAANIMATION writes a Win32 BOOL to the provided address.
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut system).cast(), 0);
        }
        enabled && system != 0
    };
    cx.set_reduce_motion(!enabled);
}

pub fn menu<T: IntoElement + gpui::Styled + 'static>(content: T) -> impl IntoElement {
    use gpui::AnimationExt;
    content.with_animation(
        "menu-entrance",
        gpui::Animation::new(std::time::Duration::from_millis(125))
            .with_easing(|t| 1. - (1. - t).powi(3)),
        |item, t| item.opacity(t).relative().top(px((t - 1.) * 4.)),
    )
}

pub fn dialog(cx: &App) -> gpui_kit::component::dialog::DialogEntrance {
    use gpui_kit::component::dialog::DialogEntrance;
    if cx.reduce_motion() {
        DialogEntrance::None
    } else {
        DialogEntrance::FadeSlide
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Position {
    left: f32,
    width: f32,
}

struct Slide {
    from: Position,
    to: Position,
    start: Instant,
    viewport: gpui::Size<gpui::Pixels>,
}

impl Slide {
    fn at(&self, now: Instant) -> Position {
        let t = now.duration_since(self.start).as_secs_f32() / 0.17;
        if t >= 1. || self.from == self.to {
            return self.to;
        }
        // Match the prototype's cubic-bezier(.22,.74,.25,1).
        let point = |t: f32, a: f32, b: f32| 3. * (1. - t) * t * ((1. - t) * a + t * b) + t * t * t;
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..12 {
            let mid = (lo + hi) * 0.5;
            if point(mid, 0.22, 0.25) < t {
                lo = mid
            } else {
                hi = mid
            }
        }
        let f = point(lo, 0.74, 1.);
        Position {
            left: self.from.left + (self.to.left - self.from.left) * f,
            width: self.from.width + (self.to.width - self.from.width) * f,
        }
    }
}

#[derive(IntoElement)]
struct Marker {
    id: &'static str,
    dest: Position,
    color: u32,
    fill: Option<(f32, u32)>,
}

impl RenderOnce for Marker {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let now = Instant::now();
        let viewport = window.viewport_size();
        let dest = self.dest;
        let state = window.use_keyed_state(self.id, cx, |_, _| Slide {
            from: dest,
            to: dest,
            start: now,
            viewport,
        });
        let pos = state.update(cx, |s, cx| {
            if cx.reduce_motion() || viewport != s.viewport {
                s.viewport = viewport;
                s.from = dest;
                s.to = dest;
                return dest;
            }
            let pos = s.at(now);
            if dest != s.to {
                s.from = pos;
                s.to = dest;
                s.start = now;
            }
            pos
        });
        if pos != dest {
            window.request_animation_frame();
        }
        let mark = div()
            .absolute()
            .left(px(pos.left.round()))
            .w(px(pos.width.round()));
        if let Some((h, fill)) = self.fill {
            mark.top_0()
                .h(px(h))
                .rounded(px(3.))
                .border_1()
                .border_color(gpui::rgba((self.color << 8) | 110))
                .bg(rgb(fill))
        } else {
            mark.bottom_0().h(px(2.)).bg(rgb(self.color))
        }
    }
}

pub fn indicator(
    id: &'static str,
    left: f32,
    width: f32,
    color: u32,
    _cx: &App,
) -> impl IntoElement + use<> {
    Marker {
        id,
        dest: Position { left, width },
        color,
        fill: None,
    }
}
pub fn segment(
    id: &'static str,
    left: f32,
    width: f32,
    height: f32,
    fg: u32,
    bg: u32,
    _cx: &App,
) -> impl IntoElement + use<> {
    Marker {
        id,
        dest: Position { left, width },
        color: fg,
        fill: Some((height, bg)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movement_continues_from_current_position() {
        let start = Instant::now();
        let mut s = Slide {
            from: Position {
                left: 0.,
                width: 74.,
            },
            to: Position {
                left: 74.,
                width: 96.,
            },
            start,
            viewport: Default::default(),
        };
        let mid = start + std::time::Duration::from_millis(55);
        let moved = s.at(mid);
        assert!((58.0..61.0).contains(&moved.left));
        s.from = moved;
        s.start = mid;
        s.to = Position {
            left: 170.,
            width: 96.,
        };
        assert_eq!(s.at(mid).left, moved.left);
        assert_eq!(s.at(mid + std::time::Duration::from_millis(170)).left, 170.);
    }
}
