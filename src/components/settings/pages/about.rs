use std::sync::OnceLock;

use gpui::{
    AnyElement, App, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use crate::{
    components::settings::{
        card::card,
        controls::{page_title, switch},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    store::{
        perf_store::AppPerfStore,
        settings_store::{settings, with_settings},
    },
    theme::{Colors, colors},
};

struct DeviceInfo {
    system: String,
    kernel: String,
    host: String,
    processor: String,
    memory: String,
}

// Read once: none of it changes while the app runs, and the CPU scan isn't free
fn device() -> &'static DeviceInfo {
    static INFO: OnceLock<DeviceInfo> = OnceLock::new();
    INFO.get_or_init(|| {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::nothing())
                .with_memory(MemoryRefreshKind::nothing().with_ram()),
        )
        .ok();
        let unknown = || "Unknown".to_string();
        let system = match (System::name(), System::os_version()) {
            (Ok(name), Ok(version)) => format!("{name} {version}"),
            (Ok(name), Err(_)) => name,
            _ => unknown(),
        };
        let cpus = sys.as_ref().map_or(&[][..], |sys| sys.cpus());
        let cores = cpus.len();
        let processor = match cpus.first() {
            Some(cpu) if !cpu.brand().is_empty() => format!("{} ({cores} cores)", cpu.brand()),
            _ => format!("{} ({cores} cores)", std::env::consts::ARCH),
        };
        DeviceInfo {
            system,
            kernel: System::kernel_version().unwrap_or_else(|_| unknown()),
            host: System::host_name().unwrap_or_else(|_| unknown()),
            processor,
            memory: format!(
                "{:.1} GB",
                sys.as_ref().map_or(0, |sys| sys.total_memory()) as f64 / 1_073_741_824.0
            ),
        }
    })
}

// A label on the left and its value on the right, split by a line from the next one
fn info_row(colors: Colors, label: &str, value: impl IntoElement, last: bool) -> AnyElement {
    div()
        .w_full()
        .child(
            div()
                .w_full()
                .min_h(px(56.0))
                .px(px(28.0))
                .py(px(12.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(24.0))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(16.0))
                        .text_color(colors.on_surface)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(14.0))
                        .text_color(colors.on_surface_variant)
                        .child(value),
                ),
        )
        .when(!last, |this| {
            this.child(
                div()
                    .mx(px(28.0))
                    .h(px(1.0))
                    .bg(colors.on_surface.opacity(0.12)),
            )
        })
        .into_any_element()
}

fn info_card(
    cx: &mut App,
    window: &mut Window,
    colors: Colors,
    title: &'static str,
    rows: Vec<(&'static str, String)>,
) -> impl IntoElement + use<> {
    let count = rows.len();
    card(cx)
        .child(subheader(title, None::<&str>, false, |_, _| {}, window, cx))
        .children(
            rows.into_iter()
                .enumerate()
                .map(|(at, (label, value))| info_row(colors, label, value, at + 1 == count)),
        )
}

pub fn about(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let info = device();
    let (perf, debug) = {
        let store = settings(cx);
        (store.perf, store.debug)
    };

    let app_card = info_card(
        cx,
        window,
        colors,
        "AVIO",
        vec![
            ("Name", "AVIO".to_string()),
            ("Source code", "https://github.com/ThatzOkay/avio".to_string()),
            ("License", "GPL-3.0-or-later".to_string()),
            ("Warranty", "None, to the extent permitted by law".to_string()),
            ("Version", env!("CARGO_PKG_VERSION").to_string()),
            (
                "Build",
                format!(
                    "{} {}",
                    std::env::consts::ARCH,
                    if cfg!(debug_assertions) { "debug" } else { "release" }
                ),
            ),
        ],
    );

    let device_card = info_card(
        cx,
        window,
        colors,
        "Device",
        vec![
            ("Operating system", info.system.clone()),
            ("Device name", info.host.clone()),
            ("Kernel", info.kernel.clone()),
            ("Processor", info.processor.clone()),
            ("Memory", info.memory.clone()),
        ],
    );

    let developer_card = card(cx)
        .child(subheader("Developer", None::<&str>, false, |_, _| {}, window, cx))
        .child(row_with(
            cx,
            "perf-overlay",
            "icons/mdi/speedometer.svg",
            "Performance overlay",
            "Frame times, CPU, memory and temperature on top of the app.",
            false,
            Some(
                switch("perf-switch", perf, true, colors, |checked, cx| {
                    with_settings(cx, |store, cx| store.set_perf(checked, cx));
                    let perf = cx.global::<AppPerfStore>().0.clone();
                    perf.update(cx, |perf, cx| perf.set_enabled(checked, cx));
                })
                .into_any_element(),
            ),
            None,
        ))
        .child(divider(cx))
        .child(row_with(
            cx,
            "debug-mode",
            "icons/mdi/bug-outline.svg",
            "Debug mode",
            "Trace what the USB, Android Auto and audio code is doing on the console.",
            false,
            Some(
                switch("debug-switch", debug, true, colors, |checked, cx| {
                    with_settings(cx, |store, cx| store.set_debug(checked, cx));
                    crate::debug::set_enabled(checked);
                })
                .into_any_element(),
            ),
            None,
        ));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "About"))
        .child(app_card)
        .child(device_card)
        .child(developer_card)
}
