use std::borrow::Cow;

use gpui::{AssetSource, SharedString};
use rust_embed::RustEmbed;

// Debug builds read from disk, release builds embed the folder in the binary.
#[derive(RustEmbed)]
#[folder = "src/assets/"]
struct Embedded;

pub struct Assets;

/// Every embedded `fonts/*.ttf` and `fonts/*.otf`. gpui maps `.SystemUIFont` to "IBM Plex Sans" on
/// Linux and does not ask the desktop, so the family is bundled instead of relying on it being
/// installed. See font.md for adding another family.
pub fn fonts() -> Vec<Cow<'static, [u8]>> {
    Embedded::iter()
        .filter(|name| {
            name.starts_with("fonts/") && (name.ends_with(".ttf") || name.ends_with(".otf"))
        })
        .filter_map(|name| Embedded::get(&name).map(|file| file.data))
        .collect()
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>, gpui::private::anyhow::Error> {
        Ok(Embedded::get(path).map(|file| file.data))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>, gpui::private::anyhow::Error> {
        Ok(Embedded::iter()
            .filter(|name| name.starts_with(path))
            .map(|name| SharedString::from(name.into_owned()))
            .collect())
    }
}
