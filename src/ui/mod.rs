pub mod choice;
pub mod controls;
pub mod frame_editor;
pub mod icons;
pub mod layout;
#[cfg(not(target_family = "wasm"))]
pub mod motion;
pub mod shortcuts;
pub mod theme;

use gpui::{Anchor, Context, Entity, EventEmitter, Window};
use gpui_kit::component::{WindowExt, notification::Notification};

pub struct Notice {
    message: String,
    error: bool,
}

pub fn feedback<T: EventEmitter<Notice> + 'static>(
    message: impl Into<String>,
    error: bool,
    cx: &mut Context<T>,
) {
    cx.emit(Notice {
        message: message.into(),
        error,
    });
}

pub fn watch_notices<T: 'static, U: EventEmitter<Notice> + 'static>(
    source: &Entity<U>,
    window: &Window,
    cx: &mut Context<T>,
) {
    cx.subscribe_in(source, window, |_, _, note: &Notice, window, cx| {
        show_notice(note.message.clone(), note.error, window, cx)
    })
    .detach();
}

pub fn show_notice(message: String, error: bool, window: &mut Window, cx: &mut gpui::App) {
    let toast = if error {
        Notification::error(message)
    } else {
        Notification::info(message)
    };
    window.push_notification(
        toast
            .id::<Notice>()
            .placement(if cfg!(target_family = "wasm") {
                Anchor::TopCenter
            } else {
                Anchor::BottomCenter
            })
            .timeout(Some(std::time::Duration::from_secs(if error {
                4
            } else {
                2
            }))),
        cx,
    );
}
