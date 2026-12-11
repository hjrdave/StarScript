# Accessibility

- **Text size**: nothing under `MIN_TEXT` (11 pt).
- **Contrast**: text at least 4.5:1 on the Panels in both themes; `theme.rs`
  `text_contrast_is_at_least_4_5_on_the_panels` checks it.
- **Not color alone**: every state also changes an icon, an outline, a dot or text.
- **Names**: every control has an accessible name and role (`widget_info`), and a toggle
  reports its on state; tests find controls by these names.
- **Keyboard**: fields, sliders and buttons take keyboard focus; `/` focuses a search field;
  every command is in the menu bar, most with a shortcut.
- **Hit targets**: a button is at least `ICON_BUTTON` (26 × 24 pt). The reset icon (20 pt) is
  the smallest target; nothing clickable is smaller.
