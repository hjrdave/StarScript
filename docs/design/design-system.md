# Design system

The design standard for StarScript Desktop: what a person or an agent follows to build a Panel,
tool or dialog that matches the rest of the app, and what a reviewer checks a UI PR against
(issue 994). It is the one place UI rules live. This page is its index; the rules are in the
topic files in `system/`. Read this page, then only the topic files your change touches.

- **Rules point at code.** Each rule names the token in `apps/desktop/src/chrome/theme.rs` or the
  shared widget (`prop_widgets`, `shell`, `search_box`, `toast`, `dialog`) that implements it.
  Build with those, never with a hand-picked color, size or `add_space`.
- **History stays traceable.** A rule settled in an issue keeps its issue number. The folders
  beside this file (`layers-panel/`, `map-panel/`...) keep each feature's mockups and
  prototypes; [Decision history](system/history.md) links them.
- **The code is the default.** The rules describe what the app does now. Where the app and
  `ui-handoff/` disagree, the design system wins; [Conflicts](system/conflicts.md) lists each
  case and how it was settled. The owner's references (the pictures in `design-system/`)
  override both.
- **New rules go in their topic file.** When an issue settles a UI rule, add it to the section of
  the topic file below that covers it, with the issue number. `standards.md` is only a pointer to
  this file. Preset rows keep their detail in `presets.md`.

## Topic files

- [Foundations](system/foundations.md): color roles, type, spacing, radii, elevation and icons:
  the tokens in `theme.rs`.
- [Layout](system/layout.md): window anatomy, the Panel spec (padding, header, Selected Layer,
  modes, sections, tabs, a tab's page, Customize dropdowns), Canvas overlays, responsive and
  collapse.
- [Components](system/components.md): each shared widget and its states: toggle buttons, search
  fields, numeric field, slider, color swatch, segmented controls, mode chip, preset rows,
  dropdowns and menus, tooltips, toast, dialog, Asset card, Layer row, Layer actions.
- [Patterns](system/patterns.md): a tool's Panel, one or several selected Objects, inherited and
  overridden values, presets and Customize, empty states, errors and confirmations, toasts or
  dialogs.
- [Interaction](system/interaction.md): shortcuts and modifiers, cursor feedback on the Canvas,
  dragging, undo.
- [Copy](system/copy.md): voice, US English, capitalization, domain terms, hints and tooltips.
- [Accessibility](system/accessibility.md): text size, contrast, not color alone,
  accessible names, keyboard and hit targets.
- [Conflicts](system/conflicts.md): where the code, `ui-handoff/` and earlier rules disagreed,
  and how each was settled.
- [Decision history](system/history.md): the mockup and prototype folders beside this file and
  what each settled.
