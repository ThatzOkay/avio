use gpui::{Fill, Hsla, hsla};

// Setter for a `SettingsStore` field that has the same name in `AppSettings`: stores it, saves it
// to the settings file and refreshes the windows
#[macro_export]
macro_rules! settings_setter {
    ($name:ident, $field:ident, $ty:ty) => {
        pub fn $name(&mut self, value: $ty, cx: &mut Context<Self>) {
            self.$field = value.clone();
            update(|s| s.$field = value);
            cx.notify();
        }
    };
}

// Setter for a field that only needs to be stored, with nothing to save
#[macro_export]
macro_rules! persisted_setter {
    ($name:ident, $field:ident, $ty:ty) => {
        pub fn $name(&mut self, value: $ty, cx: &mut Context<Self>) {
            self.$field = value;
            cx.notify();
        }
    };
}

pub fn to_fill(hex: u32) -> Fill {
    Fill::Color(to_hsla_u32(hex).into())
}

pub fn to_fill_str(hex: &str) -> Fill {
    Fill::Color(to_hsla(hex).into())
}

pub fn to_hsla_u32(hex: u32) -> Hsla {
    let r = ((hex >> 16) & 0xFF) as f32 / 255.0;
    let g = ((hex >> 8) & 0xFF) as f32 / 255.0;
    let b = (hex & 0xFF) as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let l = (max + min) / 2.0;

    let s = if delta == 0.0 {
        0.0
    } else {
        delta / (1.0 - (2.0 * l - 1.0).abs())
    };

    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };

    hsla(h / 6.0, s, l, 1.0)
}

// Example #ffffff
pub fn to_hsla(hex: &str) -> Hsla {
    let hex = hex.trim_start_matches('#');

    let r = u8::from_str_radix(&hex[0..2], 16).unwrap() as f32 / 255.0;
    let g = u8::from_str_radix(&hex[2..4], 16).unwrap() as f32 / 255.0;
    let b = u8::from_str_radix(&hex[4..6], 16).unwrap() as f32 / 255.0;

    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;

    let l = (max + min) / 2.0;

    let s = if delta == 0.0 {
        0.0
    } else {
        delta / (1.0 - (2.0 * l - 1.0).abs())
    };

    let h = if delta == 0.0 {
        0.0
    } else if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };

    hsla(h / 6.0, s, l, 1.0)
}
