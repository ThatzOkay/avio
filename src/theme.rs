use gpui::{App, Context, Entity, Global, Hsla};
use material_colors::{
    color::Rgb,
    hct::Hct,
    scheme::{Scheme, variant::SchemeContent},
};

use crate::utils::to_hsla_u32;

// Same seed avio ships with; the scheme is built the way avio's useM3Theme.ts does (SchemeContent, no extra contrast)
pub const DEFAULT_SEED: &str = "#d400ff";

// The Material 3 roles the UI reads, resolved to GPUI colours
#[derive(Clone, Copy)]
pub struct Colors {
    pub primary: Hsla,
    pub on_primary: Hsla,
    pub primary_container: Hsla,
    pub on_primary_container: Hsla,
    pub secondary: Hsla,
    pub on_secondary: Hsla,
    pub secondary_container: Hsla,
    pub on_secondary_container: Hsla,
    pub tertiary: Hsla,
    pub tertiary_container: Hsla,
    pub on_tertiary_container: Hsla,
    pub error: Hsla,
    pub error_container: Hsla,
    pub surface: Hsla,
    pub on_surface: Hsla,
    pub surface_variant: Hsla,
    pub on_surface_variant: Hsla,
    pub surface_container_low: Hsla,
    pub surface_container: Hsla,
    pub surface_container_high: Hsla,
    pub surface_container_highest: Hsla,
    pub outline: Hsla,
    pub outline_variant: Hsla,
    pub inverse_surface: Hsla,
    pub inverse_on_surface: Hsla,
    pub inverse_primary: Hsla,
}

fn color(rgb: Rgb) -> Hsla {
    to_hsla_u32(((rgb.red as u32) << 16) | ((rgb.green as u32) << 8) | rgb.blue as u32)
}

impl Colors {
    fn from_scheme(scheme: &Scheme) -> Self {
        Self {
            primary: color(scheme.primary),
            on_primary: color(scheme.on_primary),
            primary_container: color(scheme.primary_container),
            on_primary_container: color(scheme.on_primary_container),
            secondary: color(scheme.secondary),
            on_secondary: color(scheme.on_secondary),
            secondary_container: color(scheme.secondary_container),
            on_secondary_container: color(scheme.on_secondary_container),
            tertiary: color(scheme.tertiary),
            tertiary_container: color(scheme.tertiary_container),
            on_tertiary_container: color(scheme.on_tertiary_container),
            error: color(scheme.error),
            error_container: color(scheme.error_container),
            surface: color(scheme.surface),
            on_surface: color(scheme.on_surface),
            surface_variant: color(scheme.surface_variant),
            on_surface_variant: color(scheme.on_surface_variant),
            surface_container_low: color(scheme.surface_container_low),
            surface_container: color(scheme.surface_container),
            surface_container_high: color(scheme.surface_container_high),
            surface_container_highest: color(scheme.surface_container_highest),
            outline: color(scheme.outline),
            outline_variant: color(scheme.outline_variant),
            inverse_surface: color(scheme.inverse_surface),
            inverse_on_surface: color(scheme.inverse_on_surface),
            inverse_primary: color(scheme.inverse_primary),
        }
    }
}

pub struct Theme {
    dark: bool,
    seed: String,
    pub colors: Colors,
}

// Global handle to the theme entity, like `AppRouter`: observe the entity to re-render on changes
pub struct AppTheme(pub Entity<Theme>);

impl Global for AppTheme {}

// The current palette, for use in render code
pub fn colors(cx: &App) -> Colors {
    cx.global::<AppTheme>().0.read(cx).colors
}

pub fn set_dark(cx: &mut App, dark: bool) {
    let theme = cx.global::<AppTheme>().0.clone();

    theme.update(cx, |theme, cx| theme.set_dark(dark, cx));
}

pub fn set_seed(cx: &mut App, seed: String) -> bool {
    let theme = cx.global::<AppTheme>().0.clone();

    theme.update(cx, |theme, cx| theme.set_seed(seed, cx))
}

fn build_scheme(seed: &str, dark: bool) -> Option<Scheme> {
    let rgb: Rgb = seed.parse().ok()?;
    Some(SchemeContent::new(Hct::new(rgb), dark, None).scheme.into())
}

impl Default for Theme {
    fn default() -> Self {
        let saved = crate::store::settings_store::snapshot();
        // A hand-edited settings file may hold a bad seed
        let (seed, scheme) = match build_scheme(&saved.seed, saved.dark) {
            Some(scheme) => (saved.seed, scheme),
            None => (
                DEFAULT_SEED.to_string(),
                build_scheme(DEFAULT_SEED, saved.dark).expect("default seed is valid"),
            ),
        };
        Self {
            dark: saved.dark,
            seed,
            colors: Colors::from_scheme(&scheme),
        }
    }
}

impl Theme {
    pub fn dark(&self) -> bool {
        self.dark
    }

    pub fn seed(&self) -> &str {
        &self.seed
    }

    pub fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.dark = dark;
        self.rebuild();
        crate::store::settings_store::update(|s| s.dark = dark);
        cx.notify();
    }

    // Ignores seeds that aren't valid hex colors so a half-typed value doesn't wipe the palette
    pub fn set_seed(&mut self, seed: String, cx: &mut Context<Self>) -> bool {
        if build_scheme(&seed, self.dark).is_none() {
            return false;
        }
        self.seed = seed.clone();
        self.rebuild();
        crate::store::settings_store::update(|s| s.seed = seed);
        cx.notify();
        true
    }

    fn rebuild(&mut self) {
        if let Some(scheme) = build_scheme(&self.seed, self.dark) {
            self.colors = Colors::from_scheme(&scheme);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(rgb: Rgb) -> String {
        format!("#{}", rgb.as_hex())
    }

    // Reference values generated by avio's @material/material-color-utilities for the default seed
    #[test]
    fn matches_avio_palette() {
        let light = build_scheme(DEFAULT_SEED, false).unwrap();
        assert_eq!(hex(light.surface), "#faf8ff");
        assert_eq!(hex(light.primary), "#0056c9");
        assert_eq!(hex(light.surface_container), "#ecedf9");

        let dark = build_scheme(DEFAULT_SEED, true).unwrap();
        assert_eq!(hex(dark.surface), "#10131b");
        assert_eq!(hex(dark.primary), "#b0c6ff");
        assert_eq!(hex(dark.surface_container), "#1d1f27");
    }
}
