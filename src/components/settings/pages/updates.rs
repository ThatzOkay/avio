use std::{sync::atomic::Ordering, time::Duration};

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{
    components::settings::{
        card::card,
        controls::{caption, page_title},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    theme::{Colors, colors},
    update::{self, Release},
    version,
};

#[derive(Default)]
enum Check {
    #[default]
    Idle,
    Checking,
    Done(Release),
    Installing { done: u64, total: u64 },
    Failed(String),
}

// A Material 3 button: filled for the main action, tonal for the rest, with a state layer on hover
// and the disabled colors while there is nothing to press
fn m3_button(
    id: &'static str,
    label: &str,
    filled: bool,
    enabled: bool,
    colors: Colors,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (bg, fg) = if filled {
        (colors.primary, colors.on_primary)
    } else {
        (colors.secondary_container, colors.on_secondary_container)
    };
    div()
        .id(id)
        .h(px(40.0))
        .px(px(24.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .text_size(px(14.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .when(enabled, |this| {
            this.bg(bg)
                .text_color(fg)
                .cursor_pointer()
                .hover(|style| style.bg(bg.blend(fg.opacity(0.08))))
                .active(|style| style.bg(bg.blend(fg.opacity(0.10))))
                .on_click(move |_, window, cx| on_click(window, cx))
        })
        .when(!enabled, |this| {
            this.bg(colors.on_surface.opacity(0.12)).text_color(colors.on_surface.opacity(0.38))
        })
        .child(label.to_string())
        .into_any_element()
}

fn start_install(check: &gpui::Entity<Check>, asset: update::Asset, cx: &mut App) {
    let total = asset.size;
    let (task, progress) = update::install(asset);
    check.update(cx, |check, cx| {
        *check = Check::Installing { done: 0, total };
        cx.notify();
    });
    let check = check.clone();
    cx.spawn(async move |cx| {
        while !task.is_finished() {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let done = progress.load(Ordering::Relaxed);
            check.update(cx, |check, cx| {
                *check = Check::Installing { done, total };
                cx.notify();
            });
        }
        let result = task.await.map_err(|err| err.to_string()).and_then(|result| result);
        match result {
            // The new binaries are in place: start them instead of waiting for a manual restart
            Ok(()) => cx.update(|cx| cx.restart()),
            Err(err) => check.update(cx, |check, cx| {
                *check = Check::Failed(err);
                cx.notify();
            }),
        }
    })
    .detach();
}

pub fn updates(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let check = window.use_keyed_state("update-check", cx, |_, _| Check::Idle);
    let busy = matches!(check.read(cx), Check::Checking | Check::Installing { .. });

    let run_check = {
        let check = check.clone();
        move |_: &mut Window, cx: &mut App| {
            if matches!(check.read(cx), Check::Checking | Check::Installing { .. }) {
                return;
            }
            check.update(cx, |check, cx| {
                *check = Check::Checking;
                cx.notify();
            });
            let check = check.clone();
            cx.spawn(async move |cx| {
                let result = update::check().await;
                check.update(cx, |check, cx| {
                    *check = match result {
                        Ok(release) => Check::Done(release),
                        Err(err) => Check::Failed(err),
                    };
                    cx.notify();
                });
            })
            .detach();
        }
    };

    let (status, detail, release) = match check.read(cx) {
        Check::Idle => ("Not checked yet", "Look for a newer release on GitHub.".to_string(), None),
        Check::Checking => ("Checking…", String::new(), None),
        Check::Installing { done, total } => (
            "Downloading the update…",
            format!("{:.1} of {:.1} MB", *done as f64 / 1e6, *total as f64 / 1e6),
            None,
        ),
        Check::Failed(err) => ("Couldn't check for updates", err.clone(), None),
        Check::Done(release) if release.newer => (
            "An update is available",
            format!("Version {} is out.", release.version),
            Some(release.clone()),
        ),
        Check::Done(release) => (
            "You're up to date",
            if version::is_dev() {
                format!("This development build is past the latest release, {}.", release.version)
            } else {
                format!("Version {} is the latest.", release.version)
            },
            Some(release.clone()),
        ),
    };

    let current_card = card(cx)
        .child(subheader("Installed", None::<&str>, false, |_, _| {}, window, cx))
        .child(row_with(
            cx,
            "update-installed",
            "icons/mdi/information-outline.svg",
            "Version",
            &version::display(),
            false,
            None,
            None,
        ));

    let mut latest_card = card(cx)
        .child(subheader("Latest release", None::<&str>, busy, |_, _| {}, window, cx))
        .child(row_with(cx, "update-status", "icons/mdi/update.svg", status, &detail, false, None, None));

    let mut install: Option<Box<dyn Fn(&mut Window, &mut App)>> = None;
    if let Some(release) = release {
        let url = release.url.clone();
        latest_card = latest_card.child(divider(cx)).child(row_with(
            cx,
            "update-open",
            "icons/mdi/update.svg",
            "View release",
            &release.url,
            false,
            None,
            Some(Box::new(move |_, cx| cx.open_url(&url))),
        ));
        match (&release.asset, release.newer, update::install_dir().is_some()) {
            (Some(asset), true, true) => {
                let (asset, check) = (asset.clone(), check.clone());
                install = Some(Box::new(move |_: &mut Window, cx: &mut App| start_install(&check, asset.clone(), cx)));
            }
            (None, true, _) => {
                latest_card = latest_card.child(caption(colors, "This release has no build for this device."));
            }
            (_, true, false) => {
                latest_card = latest_card.child(caption(colors, "This is a development build and can't update itself."));
            }
            _ => {}
        }
        let notes = release.notes.trim();
        if release.newer && !notes.is_empty() {
            latest_card = latest_card.child(caption(colors, notes));
        }
    }

    let mut actions = vec![m3_button("update-check-button", "Check for updates", install.is_none(), !busy, colors, run_check)];
    if let Some(install) = install {
        actions.insert(0, m3_button("update-install", "Download and install", true, !busy, colors, install));
    }
    latest_card = latest_card.child(divider(cx)).child(
        div().w_full().px(px(28.0)).py(px(16.0)).flex().flex_row().flex_wrap().gap(px(8.0)).children(actions),
    );

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Updates"))
        .child(current_card)
        .child(latest_card)
}
