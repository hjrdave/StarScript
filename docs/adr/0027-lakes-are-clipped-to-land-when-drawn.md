# Lakes are clipped to land when drawn

Status: accepted (builds on ADR 0018 and ADR 0025). Issue #948.

## Context

A Lake painted across a Coastline, or on open sea, drew its water over the sea and covered the Coastline. In Wonderdraft a lake across the shore is clipped to the land, the coastline stays unbroken, and a click on open sea shows nothing. Two ways were possible: clip the Lake when it is drawn, or intersect its outline with the land when its stroke is committed.

## Decision

The renderer clips a Lake when it draws it; its stored outline is left as painted.

- **The land under it.** A Lake draws in a clip scope (the stencil a Group clipped to a Landmass uses) of the Landmasses drawn before it: those its Groups clip it to, if any, or else every Landmass that draws before it. Its fill, outline, shading and the glow on the land around it all stay inside.
- **The Coastline stays whole.** The scope leaves out each of those Landmasses' Coastline strokes, at the Shore outline's width, so the Coastline draws unbroken across a Lake that overlaps it.
- **Open sea.** A Lake Brush click on open sea still makes a Lake, and it is selected as usual, but it shows nothing until land is under it. Painting land under it later, or moving it onto land, makes it show without editing it.
- **Rivers** are not clipped: a River's mouth opens into the sea.

The scene's incremental update (ADR 0019) keeps working with clip scopes. An edit to Stamps or Labels shifts the scopes' group ranges, and a Stamp added to the top of a clipped Group joins its Group's scope. An edit to a Landmass or to water builds the content again, since scopes hold copies of their outlines.

## Considered options

- **Intersecting the Lake with the land when its stroke is committed.** Rejected: the Lake would be cut for good. Later land edits, such as Lower wearing back a coast or moving the Landmass, would leave a Lake shaped by land that is no longer there, or one that does not grow back when land comes back.
- **Not creating a Lake on open sea.** Rejected: the brush would need its own idea of where land is, and a Lake that becomes visible once land is painted under it is more forgiving.

## Consequences

- A Lake on open sea can be selected and edited, though it draws nothing.
- Golden images and anything else that draws through the GPU need a software GPU to compare (see `AGENTS.md`).
