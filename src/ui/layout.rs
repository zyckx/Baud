use gpui::Window;

pub const SIDEBAR: f32 = 278.;

pub struct Layout {
    pub slim: bool,
    #[cfg(any(target_family = "wasm", test))]
    pub compact: bool,
    pub small: bool,
    #[cfg(any(target_family = "wasm", test))]
    pub gap: f32,
    pub main_width: f32,
    pub stacked: bool,
}

pub fn layout(window: &Window) -> Layout {
    let size = window.viewport_size();
    Layout::at(size.width.as_f32(), size.height.as_f32())
}

impl Layout {
    fn at(width: f32, height: f32) -> Self {
        let compact = width < 900.;
        let slim = width < 560.;
        let small = height < 680.;
        let gap = if slim {
            9.
        } else if small {
            12.
        } else {
            16.
        };
        let main_width = width
            - if compact {
                gap * 2.
            } else {
                SIDEBAR + gap * 3.
            };
        Layout {
            slim,
            #[cfg(any(target_family = "wasm", test))]
            compact,
            small,
            #[cfg(any(target_family = "wasm", test))]
            gap,
            main_width,
            stacked: main_width < 560.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_toolbars_fit_when_the_sidebar_first_appears() {
        for height in [550., 680., 820.] {
            let drawer = Layout::at(899., height);
            let dock = Layout::at(900., height);
            assert!(drawer.compact && !dock.compact);
            assert!(!drawer.stacked && !dock.stacked);
            assert_eq!(dock.main_width + SIDEBAR + 3. * dock.gap, 900.);
            assert_eq!(drawer.main_width + 2. * drawer.gap, 899.);
        }
        let narrow = Layout::at(320., 568.);
        assert!(narrow.stacked && narrow.compact && narrow.slim && narrow.small);
    }
}
