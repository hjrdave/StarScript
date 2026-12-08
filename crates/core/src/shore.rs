//! Shore style: how a coastline is dressed (ADR 0002). Effects are drawn on the roughened
//! outline: an outline, ripple lines stepping outward over the water, shading inward from
//! the coast, and (ADR 0016) a glow outward over the water and short horizontal lines. A Map-wide default exists for Landmasses and another for Lakes; either kind can
//! override its default.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::color::Color;
use crate::extra::Extra;

/// At most this many ripple lines, to bound the geometry they cost.
pub const MAX_RIPPLES: u32 = 12;

/// The least gap between rows of water lines, in Canvas units, to bound the geometry they cost.
pub const MIN_LINE_SPACING: f64 = 1.0;

/// The most a glow or a water line can reach out from the coast, in Canvas units.
pub const MAX_REACH: f64 = 500.0;

/// A line along the coast. A width of zero draws nothing.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreOutline {
    /// In Canvas units.
    pub width: f64,
    /// The line's colour.
    pub color: Color,
}

/// Lines stepping outward from the coast over the water.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreRipples {
    /// How many lines. Zero draws nothing.
    pub count: u32,
    /// The gap between neighbouring lines, and between the coast and the first, in Canvas units.
    pub spacing: f64,
    /// The width of each line, in Canvas units.
    pub width: f64,
    /// The lines' colour.
    pub color: Color,
    /// How much each line fades relative to the one before it, from 0 (none) to 1 (the last
    /// line is invisible).
    pub fade: f64,
}

/// Shading that glows inward from the coast.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreShading {
    /// How far in the glow reaches, in Canvas units. Zero draws nothing.
    pub width: f64,
    /// The colour at the coast; its alpha is the strength there, fading to nothing inward.
    pub color: Color,
    /// How the shading fades, from 0 (linear) to 1 (soft); see [`falloff_strength`]. Files saved before
    /// it existed have 0, the linear fade they were drawn with.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub falloff: f64,
    /// How many flat steps the shading fades in, like an inked shade (issue 921), at most
    /// [`MAX_SHADING_BANDS`]. 0, as in files saved before it existed, fades smoothly.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub bands: u32,
}

/// The most steps an Inner shade can fade in.
pub const MAX_SHADING_BANDS: u32 = 12;

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

/// The Falloff of an Outer glow in files saved before it existed: the fade it was drawn with.
pub const CLASSIC_GLOW_FALLOFF: f64 = 0.25;

/// A tinted glow that fades outward from the coast over the water. A width of zero draws
/// nothing.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreGlow {
    /// How far out the glow reaches, in Canvas units.
    pub width: f64,
    /// The colour at the coast; its alpha is the strength there, fading to nothing outward.
    pub color: Color,
    /// How the glow fades, from 0 (linear) to 1 (soft); see [`falloff_strength`]. Files saved before it
    /// existed have [`CLASSIC_GLOW_FALLOFF`], the fade they were drawn with.
    #[serde(
        default = "classic_glow_falloff",
        skip_serializing_if = "is_classic_glow_falloff"
    )]
    pub falloff: f64,
}

fn classic_glow_falloff() -> f64 {
    CLASSIC_GLOW_FALLOFF
}

fn is_classic_glow_falloff(value: &f64) -> bool {
    *value == CLASSIC_GLOW_FALLOFF
}

impl Default for ShoreGlow {
    /// Off, with the colour and Falloff a switched-on glow starts with.
    fn default() -> Self {
        Self {
            width: 0.0,
            color: Color::rgba(0x9f, 0xd0, 0xcc, 0x78),
            falloff: CLASSIC_GLOW_FALLOFF,
        }
    }
}

/// How strong an Inner shade or Outer glow is at `t` of the way across it, from 1 at the coast
/// to 0 at its far edge, for a Falloff of `falloff` (0 to 1). At 0 it fades linearly, `1 - t`.
/// Up to [`CLASSIC_GLOW_FALLOFF`] it only fades faster near the coast and lingers longer,
/// `(1 - t)^n` with `n` from 1 to 1.5; beyond that it also eases out of the coast, and at 1 it
/// is `(1 - t)^3 (1 + 3t)`: slow at the coast, with a long tail that melts into nothing.
pub fn falloff_strength(falloff: f64, t: f64) -> f64 {
    let falloff = falloff.clamp(0.0, 1.0);
    let t = t.clamp(0.0, 1.0);
    let power = 1.0 + 2.0 * falloff;
    let ease = ((falloff - CLASSIC_GLOW_FALLOFF) / (1.0 - CLASSIC_GLOW_FALLOFF)).max(0.0);
    (1.0 - t).powf(power) * (1.0 + power * ease * t)
}

/// Short horizontal lines on the water beside the coast, in rows. Where the coast runs up and
/// down they are long; where it runs along they hardly show. A length of zero draws nothing.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreLines {
    /// The gap between rows, in Canvas units.
    pub spacing: f64,
    /// How far out a line runs from the coast, in Canvas units. It stops short of other land.
    pub length: f64,
    /// The width of each line, in Canvas units.
    pub width: f64,
    /// The lines' colour; they fade out along their length.
    pub color: Color,
    /// How much each line thins towards its far end, from 0 (even width) to 1 (a point).
    /// Files saved before it existed have 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub taper: f64,
    /// How uneven the lines are in length, weight and gaps, from 0 (evenly spaced, all the
    /// same) to 1 (very hand-drawn). Files saved before it existed have 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub variation: f64,
    /// How far the lines' lengths spread below `length`, from 0 (as `variation` leaves them)
    /// to 1 (from a tenth of `length` up, most of them short), like short hatching strokes.
    /// Files saved before it existed have 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub length_spread: f64,
    /// Picks which lines are uneven and how. The same seed gives the same lines.
    #[serde(default, skip_serializing_if = "is_zero_seed")]
    pub seed: u32,
    /// How far off a level coast the lines reach, in Canvas units (issue 921). Above 0 the
    /// lines hug the coast: a row draws wherever the water's stretched distance to land,
    /// √((dx / length)² + (dy / hug)²), is under the row's reach, so a steep coast throws lines
    /// straight out and a level one gets long lines lying along it. At 0, as in files saved
    /// before it existed, a line starts where a row crosses the coast.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hug: f64,
    /// How much a hugging row's reach rises and falls along its length, from 0 (steady) to 1,
    /// breaking long lines on a level coast into overlapping strokes. Files saved before it
    /// existed have 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wobble: f64,
}

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn is_zero_seed(value: &u32) -> bool {
    *value == 0
}

impl Default for ShoreLines {
    /// Off, with the values a switched-on set of lines starts with.
    fn default() -> Self {
        Self {
            spacing: 5.0,
            length: 0.0,
            width: 1.0,
            color: Color::rgba(0x86, 0xb8, 0xb4, 0xa0),
            taper: 0.0,
            variation: 0.0,
            length_spread: 0.0,
            seed: 0,
            hug: 0.0,
            wobble: 0.0,
        }
    }
}

/// The most wave marks per 10,000 square Canvas units of open water.
pub const MAX_WAVE_DENSITY: f64 = 50.0;

/// The longest a wave mark can be, in Canvas units.
pub const MAX_WAVE_SIZE: f64 = 100.0;

/// Small wavy marks scattered over the open water beyond the water lines. They are placed by
/// Canvas position and `seed` (ADR 0007) and never over land. A density of zero draws nothing.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreWaves {
    /// How many marks per 10,000 square Canvas units of water. Zero draws nothing.
    pub density: f64,
    /// How long each mark is, in Canvas units.
    pub size: f64,
    /// The marks' colour.
    pub color: Color,
    /// Picks where the marks fall and how each one looks.
    #[serde(default, skip_serializing_if = "is_zero_seed")]
    pub seed: u32,
}

impl Default for ShoreWaves {
    /// Off, with the values a switched-on set of marks starts with.
    fn default() -> Self {
        Self {
            density: 0.0,
            size: 14.0,
            color: Color::rgba(0x6c, 0x9a, 0x9c, 0xc0),
            seed: 0,
        }
    }
}

impl ShoreWaves {
    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<String> {
        let in_range = |name: &str, value: f64, min: f64, max: f64| {
            (!(value.is_finite() && (min..=max).contains(&value)))
                .then(|| format!("the wave mark {name} must be from {min} to {max}, not {value}"))
        };
        in_range("density", self.density, 0.0, MAX_WAVE_DENSITY)
            .or_else(|| in_range("size", self.size, 1.0, MAX_WAVE_SIZE))
    }
}

/// How the coast of a Landmass or Lake is drawn: outline, ripples, inner shading, and the
/// outer glow, water lines and wave marks.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
pub struct ShoreStyle {
    /// The line along the coast.
    pub outline: ShoreOutline,
    /// The lines stepping outward over the water.
    pub ripples: ShoreRipples,
    /// The shading inward from the coast.
    pub shading: ShoreShading,
    /// The glow outward over the water. Files saved before it existed have none.
    #[serde(default, skip_serializing_if = "is_default_glow")]
    pub glow: ShoreGlow,
    /// The short horizontal lines on the water. Files saved before they existed have none.
    #[serde(default, skip_serializing_if = "is_default_lines")]
    pub lines: ShoreLines,
    /// The wavy marks scattered over open water. Files saved before they existed have none.
    #[serde(default, skip_serializing_if = "is_default_waves")]
    pub waves: ShoreWaves,
    /// The name of the Shore preset last picked for this style (issue 651), so the panel can
    /// show that the style was changed since and offer to go back to it. Files saved before it
    /// existed have none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// Fields from a newer file format that this version keeps without reading.
    #[serde(flatten)]
    pub extra: Extra,
}

fn is_default_glow(glow: &ShoreGlow) -> bool {
    *glow == ShoreGlow::default()
}

fn is_default_lines(lines: &ShoreLines) -> bool {
    *lines == ShoreLines::default()
}

fn is_default_waves(waves: &ShoreWaves) -> bool {
    *waves == ShoreWaves::default()
}

impl ShoreStyle {
    /// The Map-wide default for Landmasses in new Maps (issue 916): the "Inked" preset, picked.
    pub fn landmass_default() -> Self {
        Self {
            preset: Some(INKED.to_owned()),
            ..Self::inked()
        }
    }

    /// The Map-wide Landmass default from issue 860 until issue 916, in the classic Wonderdraft
    /// style: a thin dark outline, a wide soft warm shade that darkens the land toward the coast
    /// and a wide soft dark blue-grey glow fading out over the water. No ripples, water lines or
    /// wave marks. A file saved without a Landmass default reads with it, so it looks as it did.
    pub fn landmass_gradient() -> Self {
        let waves = Self::landmass_waves();
        Self {
            outline: ShoreOutline {
                // One decimal, as the panel shows it, so editing it loses nothing.
                width: 1.2,
                color: Color::rgb(0x3e, 0x36, 0x2e),
            },
            ripples: ShoreRipples {
                count: 0,
                ..waves.ripples
            },
            shading: ShoreShading {
                width: 30.0,
                color: Color::rgba(0x8a, 0x64, 0x38, 0x80),
                falloff: 0.8,
                bands: 0,
            },
            glow: ShoreGlow {
                width: 36.0,
                color: Color::rgba(0x1e, 0x32, 0x3a, 0xb0),
                falloff: 0.8,
            },
            ..waves
        }
    }

    /// The "Waves" preset for Landmasses, the Landmass default before issue 860: a thin
    /// outline, three soft ripples and a warm inner glow. Maps saved with it keep it as their
    /// Landmass default. It was called "Classic" before issue 916, and a style saved with that
    /// name reads as Waves.
    pub fn landmass_waves() -> Self {
        Self {
            outline: ShoreOutline {
                width: 1.5,
                color: Color::rgb(0x5a, 0x46, 0x28),
            },
            ripples: ShoreRipples {
                count: 3,
                spacing: 12.0,
                width: 1.5,
                color: Color::rgba(0xff, 0xff, 0xff, 0x90),
                fade: 0.6,
            },
            shading: ShoreShading {
                width: 18.0,
                color: Color::rgba(0x8a, 0x6a, 0x38, 0x70),
                falloff: 0.0,
                bands: 0,
            },
            glow: ShoreGlow::default(),
            lines: ShoreLines::default(),
            waves: ShoreWaves::default(),
            preset: None,
            extra: Extra::new(),
        }
    }

    /// The Map-wide default for Lakes in new Maps (issue 947), after Wonderdraft's flat lakes
    /// over the pale [`Lake::DEFAULT_FILL`](crate::Lake::DEFAULT_FILL): a thin grey-green
    /// outline, a narrow dark shade just inside it that softens the edge, and a soft brown
    /// shadow on the land around the Lake. No ripples.
    pub fn lake_default() -> Self {
        Self {
            outline: ShoreOutline {
                // One decimal, as the panel shows it, so editing it loses nothing.
                width: 1.1,
                color: Color::rgb(0x68, 0x7a, 0x74),
            },
            shading: ShoreShading {
                width: 2.5,
                color: Color::rgba(0x68, 0x7a, 0x74, 0x80),
                falloff: 0.8,
                bands: 0,
            },
            glow: ShoreGlow {
                width: 12.0,
                color: Color::rgba(0x96, 0x70, 0x46, 0x6b),
                falloff: 0.8,
            },
            ..Self::lake_deep()
        }
    }

    /// The "Deep" preset, the Lake default from issue 753 until issue 947: an outline and a
    /// wide, pale shallow-water shading that fades inward, so over the deeper
    /// [`Lake::DEEP_FILL`](crate::Lake::DEEP_FILL) a Lake is light at its shore and darker
    /// toward its middle. No ripples. A file saved without a Lake default reads with it, so it
    /// looks as it did.
    pub fn lake_deep() -> Self {
        Self {
            outline: ShoreOutline {
                width: 1.0,
                color: Color::rgb(0x3a, 0x6a, 0x8a),
            },
            ripples: ShoreRipples {
                count: 0,
                ..Self::landmass_waves().ripples
            },
            shading: ShoreShading {
                width: 24.0,
                color: Color::rgba(0xa8, 0xd8, 0xea, 0xb0),
                falloff: 0.0,
                bands: 0,
            },
            glow: ShoreGlow::default(),
            lines: ShoreLines::default(),
            waves: ShoreWaves::default(),
            preset: None,
            extra: Extra::new(),
        }
    }

    /// The Lake default before issue 753: an outline and a thin dark shading at the shore.
    /// Maps saved with it keep it as their Lake default, and it still reads as a preset.
    pub fn lake_classic() -> Self {
        Self {
            shading: ShoreShading {
                width: 8.0,
                color: Color::rgba(0x2a, 0x5a, 0x7a, 0x60),
                falloff: 0.0,
                bands: 0,
            },
            ..Self::lake_deep()
        }
    }

    /// No effects at all: a bare fill.
    pub fn plain() -> Self {
        let none = Self::landmass_waves();
        Self {
            outline: ShoreOutline {
                width: 0.0,
                ..none.outline
            },
            ripples: ShoreRipples {
                count: 0,
                ..none.ripples
            },
            shading: ShoreShading {
                width: 0.0,
                ..none.shading
            },
            glow: ShoreGlow::default(),
            lines: ShoreLines::default(),
            waves: ShoreWaves::default(),
            preset: None,
            extra: Extra::new(),
        }
    }

    /// An inked look for Landmasses on a parchment sea, after Wonderdraft's default coast
    /// (issue 921): a thin dark outline, a brown shade that darkens the land inside the coast in
    /// six flat steps, a wide pale mint glow over the water, and dark water lines that hug the
    /// coast, standing straight out from steep coasts and lying long along level ones. No
    /// ripples or wave marks.
    pub fn inked() -> Self {
        Self {
            outline: ShoreOutline {
                width: 1.7,
                color: Color::rgb(0x4a, 0x42, 0x32),
            },
            ripples: ShoreRipples {
                count: 0,
                ..Self::landmass_waves().ripples
            },
            shading: ShoreShading {
                width: 28.0,
                color: Color::rgba(0x7d, 0x6a, 0x50, 0x91),
                falloff: 0.45,
                bands: 6,
            },
            glow: ShoreGlow {
                width: 45.0,
                color: Color::rgba(0x9c, 0xc6, 0xb6, 0xd1),
                falloff: 0.4,
            },
            lines: ShoreLines {
                spacing: 8.5,
                length: 47.0,
                width: 3.2,
                color: Color::rgba(0x2e, 0x2a, 0x20, 0xbd),
                taper: 0.5,
                variation: 0.75,
                length_spread: 0.5,
                seed: 1,
                hug: 29.5,
                wobble: 0.75,
            },
            // Off, with a matching colour and size for when someone turns them on.
            waves: ShoreWaves {
                density: 0.0,
                size: 14.0,
                color: Color::rgba(0x3a, 0x30, 0x24, 0xb0),
                seed: 1,
            },
            preset: None,
            extra: Extra::new(),
        }
    }

    /// The named presets offered for a kind of Object, in the order a picker lists them.
    /// Landmass-only looks (those with water lines) are not offered for Lakes.
    pub fn presets(kind: ShoreKind) -> Vec<(&'static str, Self)> {
        match kind {
            ShoreKind::Landmass => vec![(WAVES, Self::landmass_waves()), (INKED, Self::inked())],
            ShoreKind::Lake => vec![
                ("Default", Self::lake_default()),
                ("Deep", Self::lake_deep()),
                ("Classic", Self::lake_classic()),
            ],
        }
    }

    /// The name of the preset for `kind` whose fields equal this style's, if any: the preset
    /// last picked if it still looks like it, since two presets could look the same, or else
    /// the first in the list. Fields from a newer file format are not compared.
    pub fn preset_name(&self, kind: ShoreKind) -> Option<&'static str> {
        let presets = Self::presets(kind);
        let looks_like =
            |(name, preset): &(&'static str, Self)| preset.same_look(self).then_some(*name);
        let last = self.last_preset(kind);
        presets
            .iter()
            .filter(|(name, _)| last == Some(*name))
            .find_map(looks_like)
            .or_else(|| presets.iter().find_map(looks_like))
    }

    /// The name of the preset last picked for this style, under the name `kind` gives it
    /// now: a Landmass style saved with "Classic" gives "Waves", and a Lake style saved with
    /// "Default" that looks like Deep gives "Deep", since that was the Lake default until issue
    /// 947. It may name a preset that is no longer offered.
    pub fn last_preset(&self, kind: ShoreKind) -> Option<&str> {
        let name = current_name(kind, self.preset.as_deref()?);
        if kind == ShoreKind::Lake && name == "Default" && self.same_look(&Self::lake_deep()) {
            return Some("Deep");
        }
        Some(name)
    }

    /// The preset for `kind` called `name`, or once called it, with `preset` set to its name:
    /// the style a pick of it gives.
    pub fn picked(kind: ShoreKind, name: &str) -> Option<Self> {
        let name = current_name(kind, name);
        Self::presets(kind)
            .into_iter()
            .find(|(preset, _)| *preset == name)
            .map(|(name, style)| Self {
                preset: Some(name.to_owned()),
                ..style
            })
    }

    /// The preset last picked for this style, as [`ShoreStyle::picked`] gives it, while the
    /// style no longer looks like it. `None` when no preset was picked, its name is not a
    /// preset for `kind`, or nothing changed since.
    pub fn changed_from_preset(&self, kind: ShoreKind) -> Option<Self> {
        let picked = Self::picked(kind, self.last_preset(kind)?)?;
        (!picked.same_look(self)).then_some(picked)
    }

    /// Whether the two styles draw the same: every field but the preset name and fields from
    /// a newer file format.
    pub fn same_look(&self, other: &Self) -> bool {
        let plain = |style: &Self| Self {
            preset: None,
            extra: Extra::new(),
            ..style.clone()
        };
        plain(self) == plain(other)
    }

    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<String> {
        let finite_from_zero = |name: &str, value: f64| {
            (!(value.is_finite() && value >= 0.0))
                .then(|| format!("{name} must be 0 or more, not {value}"))
        };
        finite_from_zero("the outline width", self.outline.width)
            .or_else(|| finite_from_zero("the ripple width", self.ripples.width))
            .or_else(|| finite_from_zero("the shading width", self.shading.width))
            .or_else(|| {
                (!(self.glow.width.is_finite() && (0.0..=MAX_REACH).contains(&self.glow.width)))
                    .then(|| {
                        format!(
                            "the glow width must be from 0 to {MAX_REACH}, not {}",
                            self.glow.width
                        )
                    })
            })
            .or_else(|| unit_problem("the shading falloff", self.shading.falloff))
            .or_else(|| unit_problem("the glow falloff", self.glow.falloff))
            .or_else(|| {
                (self.shading.bands > MAX_SHADING_BANDS)
                    .then(|| format!("the shading can have at most {MAX_SHADING_BANDS} bands"))
            })
            .or_else(|| self.lines.problem())
            .or_else(|| self.waves.problem())
            .or_else(|| {
                (self.ripples.count > MAX_RIPPLES)
                    .then(|| format!("there can be at most {MAX_RIPPLES} ripples"))
            })
            .or_else(|| {
                (self.ripples.count > 0
                    && !(self.ripples.spacing.is_finite() && self.ripples.spacing > 0.0))
                    .then(|| {
                        format!(
                            "the ripple spacing must be above 0, not {}",
                            self.ripples.spacing
                        )
                    })
            })
            .or_else(|| {
                (!(0.0..=1.0).contains(&self.ripples.fade)).then(|| {
                    format!(
                        "the ripple fade must be from 0 to 1, not {}",
                        self.ripples.fade
                    )
                })
            })
    }
}

/// The Landmass preset with ripples over the water.
const WAVES: &str = "Waves";

/// The Landmass preset with dark hatching, the default for new Maps.
const INKED: &str = "Inked";

/// The name the preset for `kind` once called `name` has now: the Landmass "Classic" became
/// "Waves" in issue 916. Any other name is its own.
fn current_name(kind: ShoreKind, name: &str) -> &str {
    match (kind, name) {
        (ShoreKind::Landmass, "Classic") => WAVES,
        _ => name,
    }
}

/// Why `value` cannot be `name`, a fraction from 0 to 1, if it cannot.
fn unit_problem(name: &str, value: f64) -> Option<String> {
    (!(value.is_finite() && (0.0..=1.0).contains(&value)))
        .then(|| format!("{name} must be from 0 to 1, not {value}"))
}

impl ShoreLines {
    /// Why these settings cannot be used, if they cannot.
    pub fn problem(&self) -> Option<String> {
        let reach = |name: &str, value: f64, max: f64| {
            (!(value.is_finite() && (0.0..=max).contains(&value)))
                .then(|| format!("the line {name} must be from 0 to {max}, not {value}"))
        };
        let unit = |name: &str, value: f64| {
            (!(value.is_finite() && (0.0..=1.0).contains(&value)))
                .then(|| format!("the line {name} must be from 0 to 1, not {value}"))
        };
        reach("length", self.length, MAX_REACH)
            .or_else(|| reach("width", self.width, 50.0))
            .or_else(|| unit("taper", self.taper))
            .or_else(|| unit("variation", self.variation))
            .or_else(|| unit("length spread", self.length_spread))
            .or_else(|| reach("hug", self.hug, MAX_REACH))
            .or_else(|| unit("wobble", self.wobble))
            .or_else(|| {
                (!(self.spacing.is_finite()
                    && (MIN_LINE_SPACING..=MAX_REACH).contains(&self.spacing)))
                .then(|| {
                    format!(
                        "the line spacing must be from {MIN_LINE_SPACING} to {MAX_REACH}, not {}",
                        self.spacing
                    )
                })
            })
    }
}

/// The two kinds of Object that have a Shore style, and so two Map-wide defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShoreKind {
    /// The Shore style of Landmasses.
    Landmass,
    /// The Shore style of Lakes.
    Lake,
}
