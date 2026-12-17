# The Landmass Wizard replaces the land, in a Group of its own

Status: accepted (amends ADR 0018)

The Landmass Wizard makes land for a whole Map, so running it on a Map that already has land would pile new Landmasses on the old ones (#1166). It can also make dozens of Landmasses at once, which are hard to move, hide or delete when they are loose among the other Layers. ADR 0018 says tools never create a Group, with scatter strokes the one exception (ADR 0022).

## Decision

- **Replace, don't add.** `Session::replace_land` deletes every Landmass, and every Lake that overlaps one, then adds the new Landmasses. Rivers, Stamps, Labels and Lakes away from land stay. It is one Undo step, "Generate Landmasses". StarScript Desktop asks first when there is land to replace: the step can be undone, but it changes the whole Map at once.
- **One Group per run.** The new Landmasses go in a new Group named "Generated land", at the bottom of the template's Group for land, or else of the top level, so what stays draws over it. A "Generated land" Group the step leaves empty goes with its land, so runs don't pile up Groups; any other Group stays.
- **Locked land refuses the whole step.** A Lock keeps its meaning: nothing is replaced until the land is unlocked.
- **It lives in `crates/session`**, so the CLI and MCP server can run the same edit (ADR 0029). The preview in StarScript Desktop runs it on a copy of the Map and draws that copy.

## Consequences

- The "tools never create a Group" rule in ADR 0018 and `CONTEXT.md` now has two exceptions.
- Groups the user made for the old land stay, possibly empty.
