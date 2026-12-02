# Each scatter stroke makes a Group

Status: accepted (amends ADR 0018)

ADR 0018 says tools never create a Group. A scatter stroke can place dozens of Stamps, though, and the user wants to move, hide or delete one stroke's worth at once, which is hard when they are loose among the other Layers. So the Stamp tool's scatter stroke is the one exception.

## Decision

- **One Group per stroke.** A scatter stroke (a drag with the Stamp tool) puts its Stamps in a new Group, made where new Objects go: inside the active Group, else the template's Group for Stamps, else the top level. The Group and its Stamps are one Undo step. A stroke that places nothing makes no Group.
- **Name.** `group-<Stamp name>-<number>`: the name of the Asset the stroke used, as the Asset browser shows it, and a random number from 1000 to 9999. The number only tells strokes apart; it is not unique and nothing reads it.
- **A click is not a stroke.** A single click still places one loose Stamp.
- **The Stamp eraser reaches nested Groups.** With a Group active, it removes Stamps in that Group and in the Groups nested inside it, so it still reaches the stroke Groups. With no Group active it still acts on the top level only (ADR 0018), so to erase Stamps of a top-level stroke Group, make that Group active.

## Consequences

- The "tools never create a Group" rule in ADR 0018 and `CONTEXT.md` now has this one exception.
- Erasing every Stamp of a stroke leaves its Group, empty, in the Layers panel.
