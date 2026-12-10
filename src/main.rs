use gpui::{App, AppContext, TaskExt, Bounds, TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowDecorations, WindowOptions, point, px, size};

use crate::router::AppRouter;

mod app;
mod assets;
mod audio;
#[cfg(target_os = "linux")]
mod bluetooth;
#[cfg(not(target_os = "linux"))]
#[path = "bluetooth_unsupported.rs"]
mod bluetooth;
mod commands;
mod components;
mod debug;
#[cfg(target_os = "linux")]
mod network;
#[cfg(not(target_os = "linux"))]
#[path = "network_unsupported.rs"]
mod network;
mod pages;
mod paths;
mod projection;
mod radio;
mod router;
mod runtime;
mod screen;
mod shared;
mod store;
mod theme;
mod usb;
mod update;
mod usb_media;
mod utils;
mod version;
mod video;
mod window;

fn main() {
    update::clean_up();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("Failed to create Tokio runtime");

    let router = router::RouteBuilder::new()
        .add_route(
            "index",
            pages::index::Index::default(),
            Some("icons/android-auto.svg"),
            |_| true,
        )
        .add_route(
            "radio",
            pages::radio::Radio::default(),
            Some("icons/radio.svg"),
            |cx| {
                let radio_store = cx
                    .global::<crate::store::status_store::AppStatusStore>()
                    .0
                    .clone();
                radio_store.read(cx).radio_available()
            },
        )
        .add_route(
            "media", 
            pages::media::Media::default(),
             Some("icons/media.svg"), 
             |_| true)
        .add_route(
            "settings",
            pages::settings::Settings::default(),
            Some("icons/settings.svg"),
            |_| true,
        )
        .build();

    runtime::init(runtime.handle().clone());
    let _guard = runtime.enter();

    store::settings_store::load();
    debug::init();

    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(|cx: &mut App| {
            if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
                eprintln!("Failed to load bundled fonts: {error:#}");
            }

            // Stores send commands from init, so the workers have to be up before they're created.
            commands::start();
            bluetooth::start();
            network::start();
            radio::start();

            let theme = cx.new(|_| theme::Theme::default());
            cx.set_global(theme::AppTheme(theme.clone()));

            let settings = cx.new(|cx| {
                let mut store = store::settings_store::SettingsStore::default();
                store.init(cx);
                store
            });
            let bluetooth = cx.new(|cx| {
                let store = store::bluetooth_store::BluetoothStore::default();
                store.init(cx);
                store
            });
            let network = cx.new(|cx| {
                let store = store::network_store::NetworkStore::default();
                store.init(cx);
                store
            });
            let status = cx.new(|cx| {
                let store = store::status_store::StatusStore::default();
                store.init(cx);
                store
            });
            let radio = cx.new(|cx| {
                let store = store::radio_store::RadioStore::default();
                store.init(cx);
                store
            });
            let udev = cx.new(|cx| {
                let store = store::udev_store::UdevStore::default();
                store.init(cx);
                store
            });
            let perf = cx.new(|cx| {
                let store = store::perf_store::PerfStore::default();
                store.init(cx);
                store
            });
            cx.set_global(store::status_store::AppStatusStore(status.clone()));
            cx.set_global(store::radio_store::AppRadioStore(radio.clone()));
            cx.set_global(store::udev_store::AppUdevStore(udev.clone()));
            cx.set_global(store::perf_store::AppPerfStore(perf.clone()));
            cx.set_global(store::settings_store::AppSettingsStore(settings.clone()));
            cx.set_global(store::bluetooth_store::AppBluetoothStore(bluetooth.clone()));
            cx.set_global(store::network_store::AppNetworkStore(network.clone()));
            let keyboard = cx.new(|_| components::keyboard::KeyboardState::default());
            cx.set_global(components::keyboard::AppKeyboard(keyboard));

            usb::usb_service::start();

            let router = cx.new(|_| router);
            cx.set_global(AppRouter(router.clone()));
            // Wayland has no "primary" display, so fall back to any display, then to a nominal
            // size: Fullscreen's bounds are only the restore size, the compositor sizes the surface.
            let display_bounds = cx
                .primary_display()
                .or_else(|| cx.displays().into_iter().next())
                .map(|display| display.bounds())
                .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), size(px(1280.0), px(720.0))));
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Fullscreen(display_bounds)),
                    app_id: Some("nl.thatzokay.avio".into()),
                    window_decorations: Some(WindowDecorations::Server),
                    window_background: WindowBackgroundAppearance::Transparent,
                    titlebar: Some(TitlebarOptions {
                        title: Some("Avio".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |window, cx| {
                    cx.new(|cx| {
                        cx.observe(&router, |_, _, cx| {
                            store::perf_store::capture::event("router_observer notify_root");
                            cx.notify();
                        })
                        .detach();
                        cx.observe(&theme, |_, _, cx| cx.notify()).detach();
                        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
                        cx.observe(&bluetooth, |_, _, cx| cx.notify()).detach();
                        cx.observe(&network, |_, _, cx| cx.notify()).detach();
                        cx.observe(&status, |_, _, cx| cx.notify()).detach();
                        cx.observe(&radio, |_, _, cx| cx.notify()).detach();
                        cx.observe(&udev, |_, _, cx| cx.notify()).detach();
                        cx.observe(&perf, |_, _, cx| cx.notify()).detach();
                        // The video toplevel can steal focus; services ask for it back this way
                        cx.subscribe_in(
                            &status,
                            window,
                            |_, _, _: &store::status_store::FocusRequested, window, _| {
                                window.activate_window();
                            },
                        )
                        .detach();
                        app::App::new(window, cx)
                    })
                },
            )
            .detach_and_log_err(cx);

            cx.activate(true);

            #[cfg(feature = "devtools")]
            gpui_devtools::init(cx);
        });
}

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}
