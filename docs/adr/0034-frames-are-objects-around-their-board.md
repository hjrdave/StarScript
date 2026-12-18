# Frames are Objects around their board

Status: superseded by [ADR 0041](0041-one-frame-around-the-canvas-is-a-map-setting.md) (the Frame is one Map setting around the Canvas). The code it describes is gone.

Maps often have a decorative border, like Wonderdraft's Frame tool. A **Frame** is its own Object kind (`ObjectKind::Frame`, `kind` `frame` in the Map file) that stores only its settings: an `inset` from the board's edge, the band's `width`, a `style`, its `corners`, a `color` and `second_color`, and an `opacity`. Its geometry is generated from those settings and the board it frames, never stored.

## The board it frames is its membership

Every Object already belongs to a board (`Membership`: the Canvas, an Artboard, or off the boards). A Frame frames the board it belongs to. `CreateFrame` takes the board (`None` for the Canvas) and sets the membership; `SetMembership` moves a Frame to another board, as it moves any Object. Because the geometry is generated from the board's current rectangle, a Frame follows its board when the board is moved or resized. The board Commands already keep membership right: `SetPrimaryBoard` keeps each Object on its board, and deleting an Artboard sends its Objects off the boards, where a Frame frames nothing (`Map::frame_geometry` gives `None`) until it is moved to a board again.

## How the geometry is made

`starscript-core` (`frame.rs`) builds the band between the rectangle `inset` in from the board's edge and the one `width` further in. `Frame::geometry(board)` returns filled rectangles (lines are thin rectangles) and quarter circles, in Canvas units, none overlapping, so render can draw them all at the Frame's opacity. A band that doesn't fit inside its board gives no geometry.

- **Styles** (`FrameStyle`, tagged by `kind`): `line` fills the band; `double_line` has a thick line over the outer half of the band and a thin one over its inner quarter; `checkered` alternates blocks of `second_color` and `color` along it, about `block_length` long.
- **Checker blocks fit.** Each side between the `width`-wide corner squares holds an odd number of equal blocks (the odd count nearest its length over `block_length`), starting and ending in `second_color`. The corner squares are `color`, so the alternation runs unbroken around the board on any board size.
- **Corners** (`FrameCorners`): `none` lets the band turn the corner; `square` and `quarter_circle` put a `width`-wide piece in `color` in each corner, where the band stops. A quarter circle is centered on the band's inner corner, so its arc joins the outer edges of the two sides.

## Rules

- **The settings are the Frame.** `CreateFrame` and `SetFrame` carry every setting at once, as `CreateGrid` and `SetGrid` do; `Delete` removes a Frame as it does any Object. All three are undoable through `History`.
- **No outline and no position.** A Frame has no geometry of its own: `Translate`, `Transform`, the brushes and Roughness refuse it, and paste and duplicate leave it framing its board.
- **File format 1.37.** A Frame's row holds its settings in `props` and has no `geometry` blob. Settings out of range (a width of 0, a negative inset, a block shorter than `MIN_FRAME_BLOCK_LENGTH`, non-finite values) make the file damaged. Older apps refuse the `frame` kind, as they would any unknown Object kind.

## Considered options

- **A `board` field on the Frame:** rejected. It would duplicate the Object's membership, and every board Command would need to keep the two in step.
- **A Frame as a board setting, like the background:** rejected. A board may want two Frames (a thin line inside a checkered band), each with its own Stacking order, visibility and Lock, which Objects already have.
- **Frames drawn from Assets now:** left for later. `FrameStyle` is a tagged enum so an Asset-based style can be added beside the generated ones without changing the rest of the model.

## Consequences

- Render, export and the desktop Frame tool and panel come in later issues. Until then a Frame shows in the Layers panel and does not draw.
