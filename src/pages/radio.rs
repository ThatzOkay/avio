use std::rc::Rc;

use gpui::{App, Context, IntoElement, ParentElement, Render, Styled, Window, div};

use crate::store::radio_store::AppRadioStore;
use crate::{
    components::{
        radio::{dab_radio::dab_radio, fm_radio::fm_radio},
        tabs::{Tab, tabs},
    },
    store::status_store::AppStatusStore,
};

pub struct Radio {
    current_tab: String,
    // The mode last asked of the radio service, so a tab change (or the first render) activates it once
    activated: Option<String>,
}

impl Default for Radio {
    fn default() -> Self {
        Self {
            current_tab: "DAB".to_string(),
            activated: None,
        }
    }
}

pub enum TABS {
    DAB,
    FM,
}

impl Render for Radio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status_store = cx.global::<AppStatusStore>().0.clone();
        let status_store = status_store.read(cx);
        let radio_fm = status_store.radio_fm();
        let radio_dab_available = !status_store.radio_dab().is_empty();

        if self.activated.as_deref() != Some(self.current_tab.as_str()) {
            let store = cx.global::<AppRadioStore>().0.clone();
            let store = store.read(cx);
            store.activate(&self.current_tab.to_lowercase());
            self.activated = Some(self.current_tab.clone());
        }

        let entity = cx.entity();
        let on_select: Rc<dyn Fn(&str, &mut App)> = Rc::new(move |label, cx| {
            entity.update(cx, |this, cx| {
                this.current_tab = label.to_string();
                cx.notify();
            });
        });
        let content = if self.current_tab == "FM" {
            fm_radio(cx).into_any_element()
        } else {
            dab_radio(window, cx).into_any_element()
        };
        let tabs_list: Vec<Tab> = vec![
            Tab {
                label: "DAB".to_string(),
            },
            Tab {
                label: "FM".to_string(),
            },
        ];

        let tabs = if radio_fm && radio_dab_available {
            tabs(&tabs_list, &self.current_tab, on_select.clone(), cx).into_any_element()
        } else {
            div().into_any_element()
        };

        div().w_full().h_full().flex().flex_row().child(
            div()
                .w_full()
                .h_full()
                .flex()
                .flex_col()
                .items_center()
                .child(tabs)
                // Takes what the tabs leave, so the page never grows past the window
                .child(div().w_full().flex_1().min_h_0().child(content)),
        )
    }
}
