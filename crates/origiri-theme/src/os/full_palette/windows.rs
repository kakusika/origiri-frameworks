use crate::os::ColorScheme;
use crate::palette::PalettePreset;
use crate::palette::presets::fluent::{FLUENT_DARK, FLUENT_LIGHT};

pub(crate) fn detect(color_scheme: ColorScheme) -> Option<PalettePreset> {
    Some(match color_scheme {
        ColorScheme::Dark => FLUENT_DARK,
        ColorScheme::Light => FLUENT_LIGHT,
    })
}
