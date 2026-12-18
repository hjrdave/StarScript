//! The building blocks of the Properties panel (#168): section headers, numeric scrub fields,
//! sliders, color swatches, segmented controls and the inherited / overridden states.
//!
//! The widgets never touch the Editor. Each returns an [`Edit`] saying whether a drag or typed
//! entry began, changed the value, or finished, and [`LiveEdit`] turns that into one gesture,
//! so one scrub is one Undo step. A spec can be [`mixed`](ScrubSpec::mixed), for a setting that
//! differs across a multi-selection: the box says "Mixed" and an edit sets every item.

mod color;
mod edit;
mod expr;
mod gallery;
mod number;
mod picker;
mod preset;
mod provenance;
mod row;
mod section;
mod segmented;
mod swatch;
#[cfg(test)]
mod tests;
mod toggle;

use eframe::egui::{self, Color32, Sense, Stroke, StrokeKind, Vec2};
use starscript_core::{Color, Command};

use self::color::hex_text;
pub use self::color::parse_hex;
pub(crate) use self::edit::run_or_draft;
pub use self::edit::{Edit, LiveEdit};
use self::expr::eval_expression;
pub use self::gallery::Gallery;
pub use self::number::{Handle, MIXED, ScrubSpec, number_field, scrub_field, slider};
pub use self::preset::{Customize, customize_row, preset_pencil, reset_icon, section_heading};
pub use self::provenance::Provenance;
use self::provenance::{LABEL_COLUMN, gap_before_trailing, paint_label, paint_value, trailing};
pub use self::row::{checkbox_row, field_row, named_above, pair};
pub use self::section::{
    SectionHeader, disclosure_open, divider_section, panel_section, plain_section, section,
    toggle_disclosure,
};
pub use self::segmented::{segmented, segmented_stack, segmented_tabs, tab_bar};
pub use self::swatch::{
    SwatchChange, SwatchResponse, swatch, swatch_beside_opacity, swatch_field, swatch_named,
    swatch_shown_as, swatch_unlabelled,
};
pub(crate) use self::toggle::ICON_BUTTON;
pub use self::toggle::{
    ToggleState, chain_button, chip_toggle, icon_action, icon_action_enabled, icon_group,
    icon_toggle, icon_toggle_wide, icon_tristate, icon_tristate_wide, mode_buttons, mode_toggles,
    switch_row,
};
use crate::editor::{Editor, GestureId};
use crate::icons::{self, Icon};
use crate::theme::{self, metrics};

// ---------------------------------------------------------------------------------------------
// Scrub maths

/// The speed modifier held during a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speed {
    Normal,
    /// ⇧: ×10.
    Coarse,
    /// ⌥: ×0.1.
    Fine,
}

impl Speed {
    pub fn from_modifiers(modifiers: egui::Modifiers) -> Self {
        if modifiers.shift {
            Speed::Coarse
        } else if modifiers.alt {
            Speed::Fine
        } else {
            Speed::Normal
        }
    }

    pub fn factor(self) -> f64 {
        match self {
            Speed::Normal => 1.0,
            Speed::Coarse => 10.0,
            Speed::Fine => 0.1,
        }
    }
}

/// The range a field accepts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
}

impl Range {
    pub const ANY: Range = Range {
        min: f64::NEG_INFINITY,
        max: f64::INFINITY,
    };

    pub fn new(min: f64, max: f64) -> Self {
        Range { min, max }
    }

    pub fn clamp(self, value: f64) -> f64 {
        value.clamp(self.min, self.max)
    }
}

/// The value after dragging `pixels` from `start`: `step` units per pixel, scaled by the
/// speed modifier, clamped to `range`.
pub fn scrub_value(start: f64, pixels: f64, step: f64, speed: Speed, range: Range) -> f64 {
    range.clamp(start + pixels * step * speed.factor())
}

fn round_to(value: f64, decimals: usize) -> f64 {
    let scale = 10f64.powi(decimals as i32);
    (value * scale).round() / scale
}
