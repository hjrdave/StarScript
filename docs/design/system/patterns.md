# Patterns

### A tool's Panel

Header, then the Selected Layer section where the tool acts on one, then the mode section
(mode buttons, the hint, the mode's settings), then the tab section. See [Panels](layout.md#panels).

### One or several selected Objects

- One Object: its header names it; its fields edit it.
- Several: the header says what is selected ("2 Landmasses + 1 Lake"); only the settings they
  share show; a field whose values differ shows "Mixed"; an edit sets all of them in one Undo
  step.
- A toggle that is on for only some of them shows the mixed state (see
  [Toggle buttons](components.md#toggle-buttons)).

### Inherited and overridden values

- A value that follows a default (a Landmass's Shore style from the Map's) shows the link
  glyph and a dotted underline.
- An overridden value shows the accent dot before its label, the label in `gold_text` and a
  reset arrow after it.
- Never color alone (`prop_widgets::Provenance`).

### Presets and Customize

Only the main choice shows on a page: the preset thumbnails, or a group's one or two key fields.
Everything else is in a Customize dropdown under it. `presets.md` is the full spec.

### Empty states

Say in a short sentence what is missing and how to add it: "No Layers yet. Draw on the Map, or
right-click here to add a Group.", "Click the Canvas to create a Layer." Put an info icon
before it when it stands in for a row. Controls that need the missing thing stay in place,
disabled.

### Errors and confirmations

- An action that can't run is disabled, and its tooltip says why.
- A Command refused at run time shows an error toast naming what stopped it ("“Group 001” is
  locked").
- An action that loses work asks first, in a dialog: unsaved changes, deleting a Group
  with what is in it. Its buttons name the actions ("Don’t Save", "Cancel", "Save").
- An action that replaces content across the whole Map also asks first, even though one Undo
  brings it back: the Landmass Wizard's "Replace Land" asks "Are you sure you want to do this?",
  Yes or No, and Enter and Esc mean No. Its Panel says what it replaces and what stays, in a box
  in the `warn` color, and its button names the action. "Add Land", when there is nothing to
  replace, doesn't ask (issue 1166).

### Previews

A Panel that makes new content for the whole Map (the Landmass Wizard) leaves the Canvas alone
when it opens. From the first change to a setting, or its Preview button, it draws the result
on the Canvas, with a banner at the top saying it is a preview. The Map and History change only
when its primary button is clicked (and confirmed), which also ends the preview. Discard ends
it too, and the Panel stays open after both; closing the Panel or switching section drops it.
Meanwhile the Canvas only pans and zooms, as the Objects the preview stands in for are hidden,
and the app never starts with such a Panel open (issue 1166).

### Toasts or dialogs

A toast for something that happened (saved, exported, an edit was refused). A dialog only for a
decision the user must make before going on.
