# Conflicts

Where the code, `ui-handoff/` and earlier rules disagreed, and how each is settled. The handoff
is kept as history; the design system wins (issue 994).

| Topic | Handoff | App now | Settled |
| --- | --- | --- | --- |
| Left Panel width | 232 pt, resizable 200–360 | 288 pt, fixed | The app (issue 941) |
| Collapsed rail | 40 pt | 64 pt (`LAYERS_PANEL_RAIL`) | The app |
| Title bar | 30 pt | 37 pt (`TITLE_BAR_WITH_TABS`) | The app |
| UI font | The system font (SF Pro) | Inter, bundled | The app (ADR 0006) |
| Tool section | Tinted `bg_tool_section` | Not tinted; one section with the brush settings | The app (issue 977) |
| Tool dock | 40 pt from the bottom | Centered on the zoom control's line | The app (issue 974) |
| Property sections | Collapsible | Never collapse; advanced fields in Customize | The app (issue 977) |
| Land Brush modes | Draw mode plus Paint / Erase | Six mode buttons | The app |
| Lakes and Rivers | A Lake Brush and a River tool | One Water Brush with Lake, Erase and River modes | Issue 1005 |
| Erasing Stamps | A Stamp Eraser tool | The Stamp tool's Erase mode (E) | Issue 1007 |
| Inherited value | Italic and the link glyph | Dotted underline and the link glyph (no italic face bundled) | The app |
| Panel inset | 8 pt rows, some padded again | 12 pt everywhere | Issue 995 |
| Toggle buttons | Varied | `icon_toggle`, `icon_tristate` (off: `border_strong` outline), `icon_group` (on: raised, `border_strong`) and `chip_toggle` differed from the owner's reference | The reference: all paint with `toggle_colors` (issue 997) |
| Search fields | A search field | `SearchBox` everywhere | The app already matches the reference |
