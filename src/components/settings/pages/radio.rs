use gpui::{App, IntoElement, ParentElement, Styled, Window, div, px};
use rfd::FileDialog;

use crate::{
    components::{radio, settings::{card::card, divider::divider, row::row, subheader::subheader}}, store::radio_store::AppRadioStore, theme::colors,
};

pub fn radio(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);

    let radio_store = cx
        .global::<AppRadioStore>()
        .0
        .clone();

    let radio_store = radio_store.read(cx);

    let station_count = radio_store.state().dab.stations.len();

    let busy = radio_store.state().busy;

    div()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .text_size(px(24.0))
                .text_color(colors.on_surface)
                .child("Radio"),
        )
        .child(
            card(cx)
                .child(subheader(
                    "DAB stations",
                    None::<&str>,
                    false,
                    |_, _| {},
                    window,
                    cx,
                ))
                .child(row(
                    cx,
                    "icons/mdi/radio.svg",
                    "Export station list",
                    format!("{} stations and the favorites, saved as avio-dab-stations.json in a folder you pick", station_count).as_str(),
                    !busy && station_count > 0,
                    |_window, cx| {
                        let radio_store = cx
                            .global::<AppRadioStore>()
                            .0
                            .clone();

                        let radio_store = radio_store.read(cx);

                        let folder = FileDialog::new()
                            .set_directory("~")
                            .pick_folder();

                        let folder = match folder {
                            Some(folder) => folder,
                            None => return,
                        };

                        radio_store.dab_export_list(folder.into_os_string().into_string().unwrap());
                    }
                ))
                .child(divider(cx))
                    .child(row(
                    cx,
                    "icons/mdi/radio.svg",
                    "Import station list",
                    "Replaces the stations and favorites with the ones in a file you pick",
                    !busy,
                    |_window, cx| {
                        let radio_store = cx
                            .global::<AppRadioStore>()
                            .0
                            .clone();

                        let radio_store = radio_store.read(cx);

                        let file = FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .set_directory("~")
                            .pick_file();

                        let file = match file {
                            Some(file) => file,
                            None => return,
                        };

                        radio_store.dab_import_list(file.into_os_string().into_string().unwrap());
                    }
                )),
        )
}
