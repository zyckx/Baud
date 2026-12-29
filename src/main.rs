#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![cfg_attr(target_family = "wasm", no_main)]

mod app;
mod icons;
mod protocol;
mod transport;

use app::Terminal;
use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use gpui_base::Root;
use std::borrow::Cow;

#[cfg(not(target_family = "wasm"))]
fn main() {
    run(gpui_platform::application());
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use gpui_platform_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    gpui_platform::web_init();
    let platform = WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    );
    run(Application::with_platform(std::rc::Rc::new(platform)));
}

fn run(app: Application) {
    app.run(|cx: &mut App| {
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/SerialUI-Regular.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/SerialUI-SemiBold.ttf")),
            ])
            .expect("IBM Plex");
        gpui_base::init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1180.), px(790.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.), px(550.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Serial GPUI".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                let terminal = cx.new(|cx| Terminal::new(window, cx));
                cx.new(|cx| Root::new(terminal, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
