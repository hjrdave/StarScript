# Each scatter stroke makes a Group

Status: accepted (amends ADR 0018)

ADR 0018 says tools never create a Group. A scatter stroke can place dozens of Stamps, though, and the user wants to move, hide or delete one stroke's worth at once, which is hard when they are loose among the other Layers. So the Stamp tool's scatter stroke is the one exception.

## Decision

- **One Group per stroke.** A scatter stroke (a drag with the Stamp tool) puts its Stamps in a new Group, made where new Objects go: inside the active Group, else the template's Group for Stamps, else the top level. The Group and its Stamps are one Undo step. A stroke that places nothing makes no Group.
- **Name.** `<Asset name>-<count>`, such as `Pine Tree-3`: the name of the Asset the user picked, as the Asset browser shows it (not the Variant placed), and one more than the highest count that name has among the Map's Groups. Each Stamp the Stamp tool places, by a stroke or a click, is named the same way, counted among the Map's Objects, so a stroke's Group and its first Stamp can both be `Pine Tree-1`. The names are set in the same Undo step as the Stamps. (Changed by #855: the Group was `group-<Stamp name>-<random number from 1000 to 9999>`, and Stamps were `Stamp 001` on.)
- **A click is not a stroke.** A single click still places one loose Stamp.
- **The Stamp eraser reaches nested Groups.** With a Group active, it removes Stamps in that Group and in the Groups nested inside it, so it still reaches the stroke Groups. With no Group active it still acts on the top level only (ADR 0018), so to erase Stamps of a top-level stroke Group, make that Group active.

## Consequences

- The "tools never create a Group" rule in ADR 0018 and `CONTEXT.md` now has this one exception.
- Erasing every Stamp of a stroke leaves its Group, empty, in the Layers panel.
