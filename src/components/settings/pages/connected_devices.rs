use gpui::{App, IntoElement, ParentElement, Styled, Window, div};

use crate::{components::settings::controls::page_title, theme::colors};

pub fn connected_devices(_window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    div().w_full().child(page_title(colors(cx), "Connected Devices"))
}
