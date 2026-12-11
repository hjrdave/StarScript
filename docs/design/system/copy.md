# Copy

### Voice

Short and plain. Say what a control does or what happens, in the words of the domain. Hints are
one sentence and end with a period ("Hold Option to get the other mode."). Labels have no period.

### US English

UI text uses US English, and so do docs, doc comments and code identifiers, for one spelling
everywhere (issue 978):

| Write | Not |
| --- | --- |
| Color, colored, coloring | Colour, coloured, colouring |
| Customize, Customized | Customise, Customised |
| License | Licence |
| Center, centered | Centre, centred |
| Canceled, canceling | Cancelled, cancelling |
| Behavior | Behaviour |
| Gray | Grey |

Third-party names keep their own spelling, such as the "Grey Rocks" folder in a Wonderdraft pack.

### Capitalization

- Domain terms are capitalized wherever they appear: Map, Canvas, Artboard, Object, Layer,
  Group, Landmass, Lake, River, Stamp, Label, Asset, Asset pack.
- Labels, headings, hints and tooltips are sentence case ("Size jitter", "Place on",
  "Customize Flat").
- Menu items, Command names (the Undo label) and buttons that run a Command are title case
  ("Zoom to Fit", "Change Default Shore Style", "Split Apart").
- An item that opens a dialog ends in "…" ("Open…", "Manage Label styles…").
- "Artboard" is one word in all UI text (issue 972).

### Domain terms

Use the terms in `CONTEXT.md`, and never their _Avoid_ alternatives: Map (not project), Canvas
(not page), Object (not element or shape), Layer (not container), Group (not folder), Landmass
(not island), Asset (not symbol), Stamp (not instance), Command (not action). "Folder" is only
for real folders on disk.

### Hints and tooltips

- A hint under a control says how to reach what isn't shown, or what the selected mode does.
- A tooltip names the control and its shortcut; for a disabled control, why it is disabled.
- A heading doesn't repeat the name of the tab it is under (issue 995).
