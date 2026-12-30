#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![cfg_attr(target_family = "wasm", no_main)]

extern crate gpui_kit as gpui;

mod commands;
mod composer;
mod connection;
#[cfg(not(target_family = "wasm"))]
mod flash;
mod monitor;
mod platform;
mod preferences;
mod session;
mod ui;
#[cfg(not(target_family = "wasm"))]
mod updater;
mod workspace;

use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use preferences::Preferences;
use std::borrow::Cow;
use ui::{icons, theme::apply_theme};
use workspace::Workspace;

#[cfg(not(target_family = "wasm"))]
fn main() {
    if let Some(result) = updater::helper() {
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    run(gpui_kit::application());
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use gpui_kit::web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    gpui_kit::platform::web_init();
    let platform = WebPlatform::new_with_backend_and_font_fallback(
        false,
        WebBackendPreference::Auto,
        CanvasFontFallback::EmojiAndCjk,
    );
    run(Application::with_platform(std::rc::Rc::new(platform)));
}

fn run(app: Application) {
    app.with_assets(icons::Assets).run(|cx: &mut App| {
        cx.text_system()
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/SerialUI-Regular.ttf")),
                Cow::Borrowed(include_bytes!("../assets/fonts/SerialUI-SemiBold.ttf")),
            ])
            .expect("IBM Plex");
        gpui_kit::init(cx);
        ui::shortcuts::init(cx);
        gpui_kit::component::set_locale("zh-CN");
        let prefs = preferences::load::<Preferences>("preferences")
            .ok()
            .flatten()
            .unwrap_or_default();
        apply_theme(prefs.dark, cx);
        #[cfg(not(target_family = "wasm"))]
        ui::motion::configure(prefs.motion, cx);
        cx.set_global(prefs);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1180.), px(790.)), cx);
        #[cfg(not(target_family = "wasm"))]
        let options = gpui_kit::component::TitleBar::window_options();
        #[cfg(target_family = "wasm")]
        let options = WindowOptions::default();
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.), px(550.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Baud".into()),
                    ..options.titlebar.unwrap_or_default()
                }),
                ..options
            },
            cx,
            |window, cx| {
                let workspace = cx.new(|cx| Workspace::new(window, cx));
                #[cfg(not(target_family = "wasm"))]
                window.on_next_frame(updater::started);
                #[cfg(target_family = "wasm")]
                window.on_next_frame(|_, _| platform::ready());
                workspace
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
