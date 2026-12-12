use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext, Context, IntoElement, ParentElement, Styled, Window, div,
    prelude::FluentBuilder, px,
};

use crate::{
    components::{
        button::button,
        settings::{
            card::card,
            controls::{caption, page_title},
            divider::divider,
            row::row_with,
            subheader::subheader,
        },
    },
    projection::driver::aa::avio_link_driver::key_path,
    theme::colors,
};

const TIMEOUT: Duration = Duration::from_secs(3);

// What the dongle reported at the last refresh
struct Report {
    firmware: String,
    kernel: String,
    uptime_s: u32,
    phone: avio_link::PhoneState,
    bluetooth: Option<String>,
}

#[derive(Default)]
struct DongleView {
    // Whether the first refresh was started; the page is drawn again and again
    started: bool,
    busy: bool,
    // The refresh result, or why there is none
    report: Option<Result<Report, String>>,
    // What the last action (a session reset) said
    notice: Option<String>,
}

// Blocking: talks to the dongle over its control channel. The key is the one avio paired with.
fn fetch() -> Result<Report, String> {
    if !matches!(avio_link::find(), Ok(Some(_))) {
        return Err("No dongle plugged in".into());
    }
    let key = avio_link::load_or_create_key(&key_path()).map_err(|e| e.to_string())?;
    let mut dongle = avio_link::connect(&key, TIMEOUT).map_err(|e| e.to_string())?;
    let info = avio_link::read_info(&mut dongle).map_err(|e| e.to_string())?;
    let bluetooth = avio_link::bluetooth_address(&key, TIMEOUT).ok().flatten();
    Ok(Report {
        firmware: info.firmware,
        kernel: info.kernel,
        uptime_s: info.uptime_s,
        phone: info.phone,
        bluetooth,
    })
}

impl DongleView {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.started = true;
        self.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let report = cx.background_executor().spawn(async { fetch() }).await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.report = Some(report);
                cx.notify();
            });
        })
        .detach();
    }

    // Has the dongle drop the phone and arm a fresh session, then reads the dongle again
    fn reset_phone(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async {
                    let key = avio_link::load_or_create_key(&key_path())?;
                    avio_link::reset_session(&key, TIMEOUT)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.notice = Some(match result {
                    Ok(()) => "Phone session reset".into(),
                    Err(e) => format!("Reset failed: {e}"),
                });
                this.refresh(cx);
            });
        })
        .detach();
    }
}

fn phone_label(state: avio_link::PhoneState) -> &'static str {
    match state {
        avio_link::PhoneState::None => "No phone",
        avio_link::PhoneState::Attached => "Phone attached",
        avio_link::PhoneState::Armed => "Ready for Android Auto",
        avio_link::PhoneState::Live => "Android Auto running",
    }
}

fn uptime_label(seconds: u32) -> String {
    let (hours, minutes) = (seconds / 3600, seconds % 3600 / 60);
    if hours > 0 { format!("{hours} h {minutes} min") } else { format!("{minutes} min") }
}

pub fn dongle(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let view = window.use_keyed_state("dongle-view", cx, |_, _| DongleView::default());
    if !view.read(cx).started {
        view.update(cx, |view, cx| view.refresh(cx));
    }
    let (busy, notice) = {
        let view = view.read(cx);
        (view.busy, view.notice.clone())
    };

    let info_rows: Vec<AnyElement> = match &view.read(cx).report {
        None => Vec::new(),
        Some(Err(_)) => Vec::new(),
        Some(Ok(report)) => {
            let rows = [
                ("Firmware", report.firmware.clone(), "icons/mdi/chip.svg"),
                ("Kernel", report.kernel.clone(), "icons/mdi/linux.svg"),
                ("Uptime", uptime_label(report.uptime_s), "icons/mdi/update.svg"),
                ("Phone", phone_label(report.phone).to_string(), "icons/mdi/cellphone.svg"),
                (
                    "Bluetooth address",
                    report.bluetooth.clone().unwrap_or_else(|| "Not available".into()),
                    "icons/mdi/bluetooth.svg",
                ),
                (
                    // The dongle only answers a head unit that holds its key
                    "Pairing",
                    "Paired with this head unit".into(),
                    "icons/mdi/check-circle-outline.svg",
                ),
            ];
            rows.into_iter()
                .enumerate()
                .flat_map(|(index, (title, value, icon))| {
                    let mut parts = Vec::new();
                    if index > 0 {
                        parts.push(divider(cx).into_any_element());
                    }
                    parts.push(
                        row_with(cx, format!("dongle-{title}"), icon, title, &value, false, None, None)
                            .into_any_element(),
                    );
                    parts
                })
                .collect()
        }
    };
    let error = match &view.read(cx).report {
        Some(Err(error)) => Some(error.clone()),
        _ => None,
    };
    let connected = matches!(view.read(cx).report, Some(Ok(_)));

    let dongle_card = card(cx)
        .child(subheader(
            "Avio Link dongle",
            Some("icons/mdi/refresh.svg"),
            busy,
            {
                let view = view.clone();
                move |_, cx| view.update(cx, |view, cx| view.refresh(cx))
            },
            window,
            cx,
        ))
        .when_some(error, |card, error| card.child(caption(colors, &error)))
        .children(info_rows);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Dongle"))
        .child(dongle_card)
        .when(connected, |page| {
            page.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(16.0))
                    .child(button(cx, "Reset phone session", true, {
                        let view = view.clone();
                        move |_, cx| view.update(cx, |view, cx| view.reset_phone(cx))
                    }))
                    .children(notice.map(|notice| {
                        div().text_color(colors.on_surface_variant).child(notice)
                    })),
            )
        })
}
