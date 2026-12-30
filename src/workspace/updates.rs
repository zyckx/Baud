use super::{Preferences, Workspace};
use crate::{
    session::State,
    ui::show_notice,
    updater::{self, Offer, Progress, Ready},
};
use gpui::{Context, Window, prelude::*};
use gpui_kit::component::{WindowExt, notification::Notification};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

pub(super) enum Status {
    Idle,
    Checking,
    Current,
    Available(Arc<Offer>),
    Downloading {
        offer: Arc<Offer>,
        received: u64,
        total: u64,
        verifying: bool,
        cancel: Arc<AtomicBool>,
    },
    Ready(Ready),
    Preparing,
    Failed(String),
}

impl Workspace {
    pub(super) fn check_update(
        &mut self,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let prefs = cx.global::<Preferences>();
        let now = jiff::Timestamp::now().as_second();
        let due = prefs.auto_updates && now.saturating_sub(prefs.last_update_check) >= 86_400;
        if !matches!(
            self.desktop.update,
            Status::Idle | Status::Current | Status::Failed(_)
        ) || (!manual
            && (!due
                || self
                    .desktop
                    .retry_update
                    .is_some_and(|time| Instant::now() < time)))
        {
            return;
        }
        self.desktop.update = Status::Checking;
        cx.notify();
        window.refresh();
        let task = cx.background_spawn(async { updater::latest() });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, w, cx| {
                if result.is_ok() {
                    let _ = Preferences::update(cx, |p| {
                        p.last_update_check = jiff::Timestamp::now().as_second()
                    });
                    this.desktop.retry_update = None;
                } else {
                    this.desktop.retry_update = Some(Instant::now() + Duration::from_secs(900));
                }
                this.desktop.update = match result {
                    Ok(Some(offer)) => Status::Available(Arc::new(offer)),
                    Ok(None) => Status::Current,
                    Err(e) => Status::Failed(e),
                };
                if let Status::Available(offer) = &this.desktop.update
                    && !manual
                    && cx.global::<Preferences>().auto_updates
                {
                    if cx.global::<Preferences>().auto_download {
                        this.download(offer.clone(), w, cx);
                    } else {
                        Self::update_notice(
                            format!("发现新版 Baud v{}，查看更新", offer.version),
                            w,
                            cx,
                        );
                    }
                }
                cx.notify();
                w.refresh();
            });
        })
        .detach();
    }

    fn update_notice(text: String, w: &mut Window, cx: &mut Context<Self>) {
        let owner = cx.weak_entity();
        w.push_notification(
            Notification::info(text)
                .autohide(false)
                .on_click(move |_, w, cx| {
                    let _ = owner.update(cx, |v, cx| v.settings(w, cx));
                }),
            cx,
        );
    }

    pub(super) fn update_action(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        match &mut self.desktop.update {
            Status::Available(offer) => {
                let offer = offer.clone();
                self.download(offer, w, cx);
            }
            Status::Downloading { offer, cancel, .. } => {
                cancel.store(true, Ordering::Relaxed);
                self.desktop.update = Status::Available(offer.clone());
            }
            Status::Ready(_) => {
                if let Some(reason) = self.restart_blocked(cx) {
                    return show_notice(reason.into(), true, w, cx);
                }
                let Status::Ready(ready) =
                    std::mem::replace(&mut self.desktop.update, Status::Preparing)
                else {
                    unreachable!()
                };
                let worker = cx.background_spawn(async move { ready.prepare() });
                cx.spawn_in(w, async move |this, cx| {
                    let result = worker.await;
                    let _ = this.update_in(cx, |this, w, cx| {
                        match result {
                            Ok(pending) if let Some(reason) = this.restart_blocked(cx) => {
                                this.desktop.update = Status::Ready(pending.abort());
                                show_notice(reason.into(), true, w, cx);
                            }
                            Ok(pending) => match pending.commit() {
                                Ok(()) => {
                                    cx.quit();
                                    return;
                                }
                                Err(e) => this.desktop.update = Status::Failed(e),
                            },
                            Err(e) => this.desktop.update = Status::Failed(e),
                        }
                        cx.notify();
                        w.refresh();
                    });
                })
                .detach();
            }
            Status::Preparing => return,
            _ => self.check_update(true, w, cx),
        }
        cx.notify();
        w.refresh();
    }

    fn restart_blocked(&self, cx: &gpui::App) -> Option<&'static str> {
        if self.desktop.flash.read(cx).busy() {
            Some("设备操作结束后可重启更新")
        } else if self.composer.read(cx).sending() {
            Some("发送结束后可重启更新")
        } else if self.session.read(cx).state != State::Idle {
            Some("请先断开串口或退出回环")
        } else {
            None
        }
    }

    fn download(&mut self, offer: Arc<Offer>, window: &mut Window, cx: &mut Context<Self>) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.desktop.update = Status::Downloading {
            offer: offer.clone(),
            received: 0,
            total: 0,
            verifying: false,
            cancel: cancel.clone(),
        };
        let (tx, rx) = async_channel::unbounded();
        let token = cancel.clone();
        let worker = cx.background_spawn(async move {
            let mut last = Instant::now();
            offer.download(|progress| {
                if cancel.load(Ordering::Relaxed) || tx.is_closed() {
                    return Err("下载已取消".into());
                }
                if matches!(progress,Progress::Bytes(n,t) if n>0 && n<t)
                    && last.elapsed() < Duration::from_millis(90)
                {
                    return Ok(());
                }
                last = Instant::now();
                tx.try_send(progress).map_err(|_| "下载已取消".to_string())
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if token.load(Ordering::Relaxed) {
                    return;
                }
                if this
                    .update_in(cx, |v, w, cx| {
                        if let Status::Downloading {
                            received,
                            total,
                            verifying,
                            ..
                        } = &mut v.desktop.update
                        {
                            match event {
                                Progress::Bytes(done, bytes) => {
                                    *received = done;
                                    *total = bytes;
                                    *verifying = false;
                                }
                                Progress::Verifying => *verifying = true,
                            }
                            w.refresh();
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let result = worker.await;
            if token.load(Ordering::Relaxed) {
                return;
            }
            let _ = this.update_in(cx, |v, w, cx| {
                v.desktop.update = match result {
                    Ok(ready) => {
                        if !w.has_active_dialog(cx) {
                            Self::update_notice(
                                format!("v{} 已就绪，点击查看", ready.version),
                                w,
                                cx,
                            );
                        }
                        Status::Ready(ready)
                    }
                    Err(e) => {
                        show_notice(e.clone(), true, w, cx);
                        Status::Failed(e)
                    }
                };
                cx.notify();
                w.refresh();
            });
        })
        .detach();
    }
}
