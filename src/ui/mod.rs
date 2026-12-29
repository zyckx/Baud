pub mod controls;
pub mod frame_editor;
pub mod icons;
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
        let toast = if note.error {
            Notification::error(note.message.clone())
        } else {
            Notification::info(note.message.clone())
        };
        window.push_notification(
            toast
                .id::<Notice>()
                .placement(Anchor::TopCenter)
                .timeout(Some(std::time::Duration::from_secs(if note.error {
                    4
                } else {
                    2
                }))),
            cx,
        );
    })
    .detach();
}
