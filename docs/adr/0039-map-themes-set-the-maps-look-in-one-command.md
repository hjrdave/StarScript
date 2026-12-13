# Map themes set the Map's look in one Command

Status: accepted

People want one choice to change the whole look of a Map they have already drawn, and to share that look, like Wonderdraft's themes. A **Map theme** (`MapTheme`) is a named set of the Map's look settings: the background (water color, paper texture, grain, stains, vignette, wave marks), the Landmass fill color and Fill style, the Landmass and Lake Shore styles, the Lake and River colors, the Label styles and the Path style.

## A theme reuses the template's pieces

A template already sets a new Map's look through its background and `MapDefaults` (`template.rs`). A theme's Label styles carry every Label style setting, the Label box (ADR 0038) included. A theme holds the same types (`Background`, `FillStyle`, `ShoreStyle`, `LabelStyles`, `PathStyle`, `Color`) and `MapTheme::from_parts(name, background, defaults)` builds one from a template (`MapTheme::from_template`) or a Map (`MapTheme::from_map`). The built-in Parchment theme is the starter template's look, and a test keeps the two equal. Roughness is left out: it changes the shape of Coastlines, not their look.

The Map had no default for two of these, so `MapDefaults` gains `river_fill` (`Lake::DEEP_FILL`, what `River::new` uses) and `path_style` (`PathStyle::default()`, what `Path::new` uses). **File format 1.41** stores them in the `defaults` meta key; a file without them reads those values.

## Apply theme is one Command

`Command::ApplyTheme { theme, reset_overrides }` compiles to plain Ops, so it is one Undo step through `History`:

- `SetBackground` and `SetBoardBackground` give the Canvas and every Artboard the theme's background, each keeping its own texture seed: the seed picks the sheet, not the look, and a theme made from a Map stores seed 0.
- `SetDefaults` sets the look defaults and keeps the rest (Roughness, fields from newer formats).
- Label styles merge rather than replace, so no Label is left naming a missing style: a theme style gives its look to the Map's style with its id (which keeps its own name, as the user may have renamed it), else to the one with its name (which keeps its id, so its Labels follow it), and the rest are added unless the Map already uses their name. No two styles end up with one name. Built-in themes use the starter styles' fixed ids.
- Objects that **follow the defaults** change. A Landmass's Fill style and Shore style, a Lake's Shore style and a Label's style settings follow when unset (`None`), as before. Fill colors and Path styles are stored on each Object, so one follows when it equals the old default: it was drawn with it. Such Objects are restyled with `SetProperty` Ops.
- **Objects with their own settings keep them**, unless `reset_overrides` is set: then unlocked Objects drop their own Fill style and Shore style, take the theme's colors and Path style, and Labels drop their style overrides (font, size, spacing, line height, caps, fill, opacity, halo, Label box). A Label keeps its arch and curve, which place the text rather than style it.
- Lock guards an Object's own settings, so a locked Object is never reset. Following a default is not an edit of the Object, so a locked Object that follows one changes with the Map, as it already does when a default Fill style changes.

A theme with a setting out of range (`MapTheme::problem`) is refused with `CommandError::InvalidTheme`.

## Theme files are TOML

A theme file is a small TOML file: `format_version` (the Map format whose shapes it follows, read like a template's: a newer minor is fine, another major is refused), `name`, then the settings in the shapes the Map file uses. Any setting may be left out and takes the value of a new, empty Map. In a file of this format or older an unknown field is refused, so a misspelt one is an error and not silently ignored; a file from a newer minor format may carry fields this version ignores. `MapTheme::parse`, `load`, `to_toml` and `save` read and write them; every problem is a `ThemeError`, never a panic, and one read from a file names it.

TOML, like `pack.toml`, because a theme is a hand-editable file meant to be shared, often inside an Asset pack.

- **Built-in themes** are data in `assets/themes/*.toml` (Parchment, Atlas, Night), listed by `MapTheme::built_in()`.
- **Asset packs** list theme files in `[[theme]]` tables (`id`, `name`, `file`). Reading a pack checks that each is a valid theme, and a bad one is a manifest error like a missing texture. `PackLibrary::themes()` lists them, `PackLibrary::theme("pack/theme")` finds one and `Pack::load_theme` reads it.

## Considered options

- **Themes as templates:** rejected. A template makes a new Map, with its Canvas size and Groups; a theme changes an existing one and must leave its content alone.
- **Replacing the Map's Label styles with the theme's:** rejected. Labels naming a style the theme lacks would fall back to the default style and lose their look.
- **An "overridden" flag on every fill color and Path style:** rejected for now. Comparing with the old default gives the same answer for every Object drawn with the defaults, without a new field on each Object.
- **JSON, like templates:** workable, but harder to edit by hand than TOML, and packs already use TOML.

## Consequences

- The desktop theme picker, Make theme from Map and saving theme files come in later issues; render needs nothing new.
- New Rivers and Paths still take their color and style from the tool that makes them; the tools should start from `river_fill` and `path_style` once they offer themes.
