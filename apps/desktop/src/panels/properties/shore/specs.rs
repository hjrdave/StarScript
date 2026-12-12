//! The Shore style groups: the numbers and color each group edits, and which groups a Shore
//! kind draws.

use starscript_core::{
    Color, MAX_REACH, MAX_RIPPLES, MAX_SHADING_BANDS, MAX_WAVE_DENSITY, MAX_WAVE_SIZE,
    MIN_LINE_SPACING, ShoreKind, ShoreStyle,
};

/// A number in a Shore style: its accessible name, the short name painted in its box, how it
/// is read and written, and how it is shown.
pub(super) struct Number {
    pub(super) label: &'static str,
    pub(super) short: &'static str,
    pub(super) get: fn(&ShoreStyle) -> f64,
    pub(super) set: fn(&mut ShoreStyle, f64),
    /// The shown value is the stored one times this (100 for a fraction shown as a percentage).
    pub(super) scale: f64,
    pub(super) unit: &'static str,
    /// The least stored value.
    pub(super) min: f64,
    /// The most shown value.
    pub(super) max: f64,
    pub(super) step: f64,
    pub(super) decimals: usize,
}

impl Number {
    /// A length in Canvas units, from 0 to `max`.
    fn length(
        label: &'static str,
        short: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
        max: f64,
    ) -> Self {
        Self {
            label,
            short,
            get,
            set,
            scale: 1.0,
            unit: " u",
            min: 0.0,
            max,
            step: 0.1,
            decimals: 1,
        }
    }

    /// A whole number from 0 to `max`: a count or a seed.
    fn whole(
        label: &'static str,
        short: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
        max: f64,
    ) -> Self {
        Self {
            unit: "",
            step: 1.0,
            decimals: 0,
            ..Self::length(label, short, get, set, max)
        }
    }

    /// A fraction from 0 to 1, shown as a percentage.
    fn percent(
        label: &'static str,
        short: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
    ) -> Self {
        Self {
            scale: 100.0,
            unit: "%",
            max: 100.0,
            step: 1.0,
            decimals: 0,
            ..Self::length(label, short, get, set, 1.0)
        }
    }

    /// The alpha of a color (0 to 255), shown as an opacity percentage.
    fn opacity(
        label: &'static str,
        get: fn(&ShoreStyle) -> f64,
        set: fn(&mut ShoreStyle, f64),
    ) -> Self {
        Self {
            scale: 100.0 / 255.0,
            ..Self::percent(label, "Opacity", get, set)
        }
    }

    fn min(self, min: f64) -> Self {
        Self { min, ..self }
    }
}

/// An alpha from a value the opacity field gave.
fn alpha(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// A color in a Shore style: its accessible name and how it is read and written.
pub(super) struct ColorField {
    pub(super) label: &'static str,
    pub(super) get: fn(&ShoreStyle) -> Color,
    pub(super) set: fn(&mut ShoreStyle, Color),
}

/// One group of the Shore fields, a section with a reset of its own: its rows of numbers, then its color with the opacity. The first
/// number is the one that turns the group off at 0.
pub(super) struct Group {
    pub(super) name: &'static str,
    pub(super) rows: Vec<(Number, Option<Number>)>,
    pub(super) color: ColorField,
    pub(super) opacity: Number,
    /// What the first number becomes when the group is turned on with nothing better to take
    /// it from.
    pub(super) on: f64,
    /// Whether two styles have the same values in this group.
    pub(super) same: fn(&ShoreStyle, &ShoreStyle) -> bool,
    /// Copies this group's values from the second style into the first.
    pub(super) restore: fn(&mut ShoreStyle, &ShoreStyle),
}

/// The groups of the Shore fields that `kind` draws, in order. Lakes draw no water lines or wave
/// marks (ADR 0016), so their Details leave those out (#700); they do draw an outer glow, the
/// shadow on the land around them (#947). Rivers share the Lakes' Shore kind but draw no glow,
/// so `glow` is false when every style edited is a River's.
pub(super) fn groups(kind: ShoreKind, glow: bool) -> Vec<Group> {
    let mut groups = vec![outline(), ripples(), inner_shade()];
    if glow || kind == ShoreKind::Landmass {
        groups.push(outer_glow());
    }
    if kind == ShoreKind::Landmass {
        groups.extend([water_lines(), wave_marks()]);
    }
    groups
}

fn outline() -> Group {
    Group {
        name: "Outline",
        rows: vec![(
            Number::length(
                "Outline width",
                "W",
                |s| s.outline.width,
                |s, v| s.outline.width = v,
                100.0,
            ),
            None,
        )],
        color: ColorField {
            label: "Outline color",
            get: |s| s.outline.color,
            set: |s, c| s.outline.color = c,
        },
        opacity: Number::opacity(
            "Outline opacity",
            |s| f64::from(s.outline.color.a),
            |s, v| s.outline.color.a = alpha(v),
        ),
        on: 1.5,
        same: |a, b| a.outline == b.outline,
        restore: |s, p| s.outline = p.outline.clone(),
    }
}

fn ripples() -> Group {
    Group {
        name: "Ripples",
        rows: vec![
            (
                Number::whole(
                    "Ripple count",
                    "Count",
                    |s| f64::from(s.ripples.count),
                    |s, v| s.ripples.count = v as u32,
                    f64::from(MAX_RIPPLES),
                ),
                Some(Number::length(
                    "Ripple spacing",
                    "Gap",
                    |s| s.ripples.spacing,
                    |s, v| s.ripples.spacing = v,
                    500.0,
                )),
            ),
            (
                Number::length(
                    "Ripple line width",
                    "W",
                    |s| s.ripples.width,
                    |s, v| s.ripples.width = v,
                    50.0,
                ),
                Some(Number {
                    unit: "",
                    step: 0.01,
                    decimals: 2,
                    ..Number::length(
                        "Ripple fade",
                        "Fade",
                        |s| s.ripples.fade,
                        |s, v| s.ripples.fade = v,
                        1.0,
                    )
                }),
            ),
        ],
        color: ColorField {
            label: "Ripple line color",
            get: |s| s.ripples.color,
            set: |s, c| s.ripples.color = c,
        },
        opacity: Number::opacity(
            "Ripple line opacity",
            |s| f64::from(s.ripples.color.a),
            |s, v| s.ripples.color.a = alpha(v),
        ),
        on: 3.0,
        same: |a, b| a.ripples == b.ripples,
        restore: |s, p| s.ripples = p.ripples.clone(),
    }
}

fn inner_shade() -> Group {
    Group {
        name: "Inner shade",
        rows: vec![
            (
                Number::length(
                    "Shade width",
                    "W",
                    |s| s.shading.width,
                    |s, v| s.shading.width = v,
                    500.0,
                ),
                Some(Number::percent(
                    "Shade falloff",
                    "Falloff",
                    |s| s.shading.falloff,
                    |s, v| s.shading.falloff = v,
                )),
            ),
            (
                Number::whole(
                    "Shade bands",
                    "Bands",
                    |s| f64::from(s.shading.bands),
                    |s, v| s.shading.bands = v as u32,
                    f64::from(MAX_SHADING_BANDS),
                ),
                None,
            ),
        ],
        color: ColorField {
            label: "Shade color",
            get: |s| s.shading.color,
            set: |s, c| s.shading.color = c,
        },
        opacity: Number::opacity(
            "Shade opacity",
            |s| f64::from(s.shading.color.a),
            |s, v| s.shading.color.a = alpha(v),
        ),
        on: 18.0,
        same: |a, b| a.shading == b.shading,
        restore: |s, p| s.shading = p.shading.clone(),
    }
}

fn outer_glow() -> Group {
    Group {
        name: "Outer glow",
        rows: vec![(
            Number::length(
                "Glow width",
                "W",
                |s| s.glow.width,
                |s, v| s.glow.width = v,
                MAX_REACH,
            ),
            Some(Number::percent(
                "Glow falloff",
                "Falloff",
                |s| s.glow.falloff,
                |s, v| s.glow.falloff = v,
            )),
        )],
        color: ColorField {
            label: "Glow color",
            get: |s| s.glow.color,
            set: |s, c| s.glow.color = c,
        },
        opacity: Number::opacity(
            "Glow opacity",
            |s| f64::from(s.glow.color.a),
            |s, v| s.glow.color.a = alpha(v),
        ),
        on: 26.0,
        same: |a, b| a.glow == b.glow,
        restore: |s, p| s.glow = p.glow,
    }
}

fn water_lines() -> Group {
    Group {
        name: "Water lines",
        rows: vec![
            (
                Number::length(
                    "Water line length",
                    "Length",
                    |s| s.lines.length,
                    |s, v| s.lines.length = v,
                    MAX_REACH,
                ),
                Some(
                    Number::length(
                        "Water line spacing",
                        "Gap",
                        |s| s.lines.spacing,
                        |s, v| s.lines.spacing = v,
                        MAX_REACH,
                    )
                    .min(MIN_LINE_SPACING),
                ),
            ),
            (
                Number::length(
                    "Water line width",
                    "W",
                    |s| s.lines.width,
                    |s, v| s.lines.width = v,
                    50.0,
                ),
                Some(Number::percent(
                    "Water line taper",
                    "Taper",
                    |s| s.lines.taper,
                    |s, v| s.lines.taper = v,
                )),
            ),
            (
                Number::percent(
                    "Water line variation",
                    "Vary",
                    |s| s.lines.variation,
                    |s, v| s.lines.variation = v,
                ),
                Some(Number::percent(
                    "Water line length spread",
                    "Spread",
                    |s| s.lines.length_spread,
                    |s, v| s.lines.length_spread = v,
                )),
            ),
            (
                Number::length(
                    "Water line hug",
                    "Hug",
                    |s| s.lines.hug,
                    |s, v| s.lines.hug = v,
                    MAX_REACH,
                ),
                Some(Number::percent(
                    "Water line wobble",
                    "Wobble",
                    |s| s.lines.wobble,
                    |s, v| s.lines.wobble = v,
                )),
            ),
            (
                Number::whole(
                    "Water line seed",
                    "Seed",
                    |s| f64::from(s.lines.seed),
                    |s, v| s.lines.seed = v as u32,
                    f64::from(u32::MAX),
                ),
                None,
            ),
        ],
        color: ColorField {
            label: "Water line color",
            get: |s| s.lines.color,
            set: |s, c| s.lines.color = c,
        },
        opacity: Number::opacity(
            "Water line opacity",
            |s| f64::from(s.lines.color.a),
            |s, v| s.lines.color.a = alpha(v),
        ),
        on: 36.0,
        same: |a, b| a.lines == b.lines,
        restore: |s, p| s.lines = p.lines,
    }
}

fn wave_marks() -> Group {
    Group {
        name: "Wave marks",
        rows: vec![
            (
                Number {
                    unit: "",
                    ..Number::length(
                        "Wave mark density",
                        "Density",
                        |s| s.waves.density,
                        |s, v| s.waves.density = v,
                        MAX_WAVE_DENSITY,
                    )
                },
                Some(
                    Number::length(
                        "Wave mark size",
                        "Size",
                        |s| s.waves.size,
                        |s, v| s.waves.size = v,
                        MAX_WAVE_SIZE,
                    )
                    .min(1.0),
                ),
            ),
            (
                Number::whole(
                    "Wave mark seed",
                    "Seed",
                    |s| f64::from(s.waves.seed),
                    |s, v| s.waves.seed = v as u32,
                    f64::from(u32::MAX),
                ),
                None,
            ),
        ],
        color: ColorField {
            label: "Wave mark color",
            get: |s| s.waves.color,
            set: |s, c| s.waves.color = c,
        },
        opacity: Number::opacity(
            "Wave mark opacity",
            |s| f64::from(s.waves.color.a),
            |s, v| s.waves.color.a = alpha(v),
        ),
        on: 2.0,
        same: |a, b| a.waves == b.waves,
        restore: |s, p| s.waves = p.waves,
    }
}
