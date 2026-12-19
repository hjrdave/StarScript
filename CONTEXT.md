# StarScript

An application for drawing fantasy maps, native and cross-platform. Its defining idea is Figma-style layers: everything on a map stays editable, nothing is baked into pixels.

## Language

### Product

**StarScript**:
The product as a whole, and the name the desktop app shows its users.
_Avoid_: StarScript Map Maker, Map Maker, Fantasy Map Maker

**StarScript Desktop**:
The native desktop app that edits Maps. Used in the repo and on the docs site to tell it apart from the other StarScript apps; inside the app it is just StarScript.
_Avoid_: the editor, the Mac app

**StarScript CLI**:
The planned command-line interface to StarScript Maps.

**StarScript MCP server**:
The planned interface through which AI agents drive StarScript.

**StarScript docs site**:
The planned website with StarScript's documentation and downloads.
_Avoid_: website

### Maps

**Map**:
One document the user creates and edits, made of a Canvas and a tree of Groups and Objects.
_Avoid_: Project, file

**Canvas**:
The main, primary drawing area of a Map, with a fixed size and a real-world scale chosen when the Map is created. The tool and the Properties section that resize it are called Canvas too.
_Avoid_: Board, page

**Artboard**:
A secondary area of a Map, separate from the Canvas, that the user draws on and places Assets in. A Map has one Canvas and may have several Artboards, each with its own name, size, position and background. The editor draws every board and clips each Object at the edge of its own board; Export draws the Canvas only. The Artboard tool (key A) selects, moves, resizes and draws them, and New Artboard is in the Map menu. The Artboards section of the left sidebar is the one panel for the Canvas and every Artboard: the list of boards, then the settings of the selected row (name, size, scale, anchor, position, background and actions). It is always available.
_Avoid_: Art board, Board, page, frame

**Reference image**:
A PNG or JPEG picture under the Map that the user traces over, as with Wonderdraft's Trace tool. A Map has at most one, with a position, a scale and an opacity. It is not an Object, and Export never includes it.
_Avoid_: Trace image, background image, underlay

**Off-Canvas**:
The space outside the Canvas edge. Objects placed there draw in full instead of being clipped at the Canvas edge, and Export leaves them out.
_Avoid_: Pasteboard, overflow

**Object**:
Any single thing placed on a Map, such as a Landmass, a placed asset or a Label. It shows in the Layers panel as a Layer of its own, inside a Group or at the top level of the list, and has its own visibility, opacity, lock and pin.
_Avoid_: Element, shape

**Node**:
An entry in the Map's tree: a Group or an Object. Used in `core` and the layer tree (`Node`, `Map::node()`). It is not a Coastline vertex; those are called points in the UI and `NodeRef` in code.
_Avoid_: Item (for a single entry), element

**Layer**:
One row in the Layers panel. Every Landmass, Lake, River, Stamp, Label and Path is its own Layer. In code the container is `Group` (`Node::Group`); files, scripts and templates still spell it `layer` (ADR 0018).
_Avoid_: Container, frame

**Group**:
A container in the Map's ordered tree that holds Objects and other Groups, and has a name, visibility, lock and opacity. It shows as a folder in the Layers panel. Groups exist only when the user makes one; tools never create a Group, except that each scatter stroke puts its Stamps in a new Group (ADR 0022) and the Landmass Wizard puts its land in one (ADR 0040).
_Avoid_: Folder, collection, Layer (for the container)

**Link**:
A relationship that makes Layers and Objects move and transform together while each keeps its own place in the tree, even in different Groups. A locked member blocks the move for the whole set.
_Avoid_: Bind, attach, constraint

**Stacking order**:
The single top-to-bottom order of the Map's tree that decides what draws above what.
_Avoid_: Z-order, depth

**Clip**:
A relationship that restricts a Layer to the shape of a Landmass, so its contents show only where there is land and not where a Lake or River covers it.
_Avoid_: Mask

### Land and water

**Landmass**:
An Object that is a filled region of land, made of one or more parts, each with an outer boundary and optional holes that show ocean.
_Avoid_: Island, continent, land shape

**Coastline**:
The boundary of a Landmass. It is not an Object of its own; it is what shore styling and Roughness act on. Its vertices are called points in the UI (`NodeRef` in code).
_Avoid_: Shore path, outline

**Lake**:
An Object that is a closed region of fresh water drawn above land, separate from any Landmass. It shows only where there is land under it, and the Coastline draws across it (ADR 0027).
_Avoid_: Pond, hole

**River**:
An Object of fresh water that follows a path of points from source to mouth, each point with its own width, so it tapers and bends between them. Its outline is generated from the path and is never edited directly; it draws with the Lakes and ends square at its mouth where it meets other water.
_Avoid_: Stream, creek, water line

**Grid**:
Square or hex cells (pointy-top or flat-top) laid over the whole Map, for battle maps and hex crawls, like Wonderdraft's Grid. A Map has at most one. It is a Map setting, not an Object or a Layer: an origin (the Canvas's center to start with), rotation, cell size, line color, thickness and opacity, whether it is shown (hiding it keeps the settings), and where it draws: over everything, under Labels (the default) or under Stamps, always under the Frame. Its lines are generated from those settings (ADR 0042).
_Avoid_: Graticule, overlay, tiles

**Path**:
An Object that is a line through points, smoothed into a curve between them, for a road, trail, sea route or border. It may be closed (a border), and any segment may be straight. It is drawn in a Path style (ADR 0033).
_Avoid_: Road (for the Object), polyline, route

**Windrose**:
An Object that is a compass rose: a star of 4, 8, 16 or 32 points (or an Asset drawn in its place) at a center, with a rotation and size, and its Rhumb lines. The star and the lines are generated from those settings (ADR 0035).
_Avoid_: Compass, compass rose (for the Object), wind rose

**Rhumb line**:
One of the lines a Windrose radiates across the Map from its center, evenly spaced, solid or dashed, running to the edge of the Canvas unless given a length.
_Avoid_: Loxodrome, ray, bearing line

**Scale bar**:
An Object that shows a real-world distance, such as 100 miles, as a bar in divisions with numbers above it, in blocks, ticks or a double line. It stores the distance, not a length on the Canvas, so its drawn length follows the Map's scale (ADR 0036).
_Avoid_: Scale (for the Object), ruler, legend

**Cartography tool**:
The tool (key C) for Windroses and Scale bars, after the Stamp tool in the tool dock. Its modes: Select, where a click selects a Windrose or Scale bar and a drag on its box moves, resizes or turns it, and Windrose and Scale Bar, which place one.
_Avoid_: Compass tool, map furniture tool

**Path tool**:
The tool (key P) for Paths, between the Water Brush and the Label tool in the tool dock. Its modes: Select, where a click on a Path's line selects it and a drag moves it; Draw, the mode it opens in, where clicks place a new Path's points (double-click or Enter finishes, clicking the first point closes it); and Edit Points, which edits the selected Path's points.
_Avoid_: Road tool, line tool, pen tool

**Path style**:
How a Path is drawn: a pattern (solid, dashed, dotted or double-line), a width and a color, stored with each Path. Named presets (Road, Trail, Sea Route, Border) give a starting style.
_Avoid_: Line style, stroke

**Frame**:
The decorative border around the Canvas, like Wonderdraft's Frame. A Map has at most one, and Artboards never get one. It is a Map setting, not an Object or a Layer: a band an inset in from the Canvas edge, with a width, one of ten styles (Line, Double Line, Checkered, Stepped Corners, Scooped Corners, Diamonds, Greek Key, Rope, Waves, Gilded Molding), a color, a second color, an opacity and a margin. Its pieces are generated from those settings and the Canvas, so it follows the Canvas when it is resized, and it draws above everything on the Canvas (ADR 0041).
_Avoid_: Border, neatline

**Frame margin**:
The strip of a Frame from the Canvas edge to the band's inner edge, filled with the Canvas's water color, a color of its own, or nothing, so the Map shows through. The Frame's opacity doesn't fade it.
_Avoid_: Matte, padding

**Roughness**:
Generated fractal detail added to a Coastline from an amount, a scale and a seed, so a smooth stored outline renders as a jagged coast.
_Avoid_: Noise, jitter, fractalisation

**Irregularity**:
How far the Land Brush pushes a stroke's outline out and in, at the scale of the brush, so strokes paint lobed, natural shapes instead of round ones. Unlike Roughness it is stored in the outline, as points that can be edited; Roughness then adds its finer detail on top. Zero paints round strokes. Raise and Lower have an Irregularity of their own, which pushes the edge of the land each click or pass makes out and in, so it makes bays and headlands; a drag scatters at any Irregularity. The Water Brush has one too, for Lakes: how much the brush varies a Lake's edge, giving arms, necks and small droplets of water beside it, with each click a different Lake. Zero paints round Lakes (ADR 0025).
_Avoid_: Wobble

**Detail**:
How fine the Water Brush's Lake variation goes, from 1 to 3: higher values add smaller wiggles to a Lake's edge on top of its large lobes. It has no effect at an Irregularity of zero.
_Avoid_: Octaves, complexity

**Raise**:
A Land Brush mode that builds land up a little at a time with a soft brush, most at the brush's center and nothing at its edge. A click on water makes a speck of land, and each click on the same spot grows it less than the last, until it stops well inside the brush. A drag scatters islets, and further passes fill in the gaps between them; a few passes across a narrow strait bridge it (ADR 0024). Alt switches it to Lower.
_Avoid_: Grow, extrude, height brush

**Lower**:
A Land Brush mode that wears land down a little at a time with a soft brush. Clicks wear a spot away a little less each time, stopping inside the brush. A drag scatters pits of water through the land, and further passes join them up: a few passes cut a channel, which can split a Landmass and leave islets behind (ADR 0024). Alt switches it to Raise.
_Avoid_: Dig, sink, carve

**Landmass Wizard**:
Generates random Landmasses from settings: a type (a Continent, whose land runs off the edges as if it went on past them, or an Island, with water all around), how much of the Map is land, a feature scale from many small Landmasses to a few large ones, and a seed. The same settings and seed always give the same Landmasses. Holes in the generated land are filled in, so each Landmass is one solid part; it adds them all as one Undo step. In StarScript Desktop that step also replaces the Map's land: every Landmass and the Lakes in them go, Rivers, Stamps and Labels stay, and the new Landmasses are in a Group named "Generated land" (ADR 0040).
_Avoid_: Terrain generator, random map

**Heightmap Importer**:
Turns a grayscale or black-and-white PNG or JPEG into Landmasses, like Wonderdraft's: land is where the image is lighter than a sea level (or darker, if dark is land), stretched over an area of the Canvas, after an optional smoothing, with specks below a minimum size dropped. Water enclosed by land is filled in, as the Landmass Wizard fills its holes; it adds them all as one Undo step (ADR 0037).
_Avoid_: Heightmap tool, image import

**Fill style**:
How a Landmass's fill color is drawn: flat, or with Grain (fine speckle with an amount and a size), Mottle (large soft patches of a second color, with a scale, a contrast and a seed), or both. It is separate from the color, so switching it keeps the color. The Properties panel offers two finishes: Flat, and Aged (a cloudy Mottle with a fine Grain over it, like old paper). The Map has a default (Aged in new Maps) that a Landmass follows until it sets its own. Lakes and Rivers have none.
_Avoid_: Texture, pattern, Mottled (the finish's old name)

**Shore style**:
The set of effects drawn along a Coastline: outline, ripple lines, inner shading, an outer glow, and for a Landmass short horizontal water lines. A Landmass's glow lies over the water and a Lake's over the land around it; a River draws none. A Map has a default, and each Landmass, Lake or River may override it. Rivers use the Lakes' default. New Maps draw Lakes flat and pale with a soft brown shadow on the land; the deep blue look of older Maps is the Deep preset.
_Avoid_: Coast effect, border style

**Map theme**:
A named set of a Map's look settings: the background, the Landmass color and Fill style, the Shore styles, the Lake and River colors, the Label styles and the Path style. Applying one changes the look of the whole Map in one Undo step: Objects that follow the Map's defaults change, and Objects with their own settings keep them unless the reset option is on. Themes are saved as theme files that can be shared on their own or in an Asset pack.
_Avoid_: Skin, palette, preset (a preset is one style's named settings)

### Assets

**Asset**:
A reusable piece of map art, such as a mountain or a castle, defined in an Asset pack.
_Avoid_: Symbol, prop, icon

**Asset pack**:
A named bundle of Assets with a manifest that records each Asset's metadata, author and license.
_Avoid_: Library, set, collection

**Sprite**:
An Asset's rasterised art together with its pick shape, which `render` draws and `core` hit-tests (`Sprite`, `SpriteStore`, `SpriteShape`). An implementation term; the user sees Assets and Stamps.
_Avoid_: Image, bitmap

**Stamp**:
An Object that places one Asset on a Map, with its own position, scale, rotation, flip, tint, fill color and opacity.
_Avoid_: Instance, symbol, placed asset

**Anchor**:
The point of an Asset that sits on the ground, such as a mountain's base center. Stamps are positioned, rotated, scaled and depth-sorted by it.
_Avoid_: Origin, pivot, hotspot

**Variant group**:
A set of interchangeable Assets, such as six mountain peaks, from which brushes pick at random.
_Avoid_: Variation, family

**Silhouette**:
The inside area of an Asset, filled with a color beneath its line art so that overlapping Stamps hide one another.
_Avoid_: Mask, backing

**Depth sort**:
A Layer setting that draws the Stamps directly inside it by their Anchor's height on the Map, lower in front, instead of by tree order.
_Avoid_: Y-sort, z-sort

### Editing

**Command**:
One named edit to a Map, such as placing Stamps or uniting two Landmasses. Every change to a Map, whether from the user or an agent, is a Command.
_Avoid_: Action, operation, edit, mutation

**Op**:
One primitive edit that a Command compiles into, such as inserting an Object or setting a property. Applying an Op returns its inverse, which is how Undo works (ADR 0004). A core-internal term; the user never sees it.
_Avoid_: Mutation, primitive

**Transaction**:
History's open group of Ops that becomes one Undo step when it commits, or is rolled back. A core-internal term; messages shown to the user say Undo step.
_Avoid_: Batch

**Undo step**:
The group of Commands that one gesture or one agent action produced, undone and redone together.
_Avoid_: History entry

**Lock**:
A setting on a Layer or Object, inherited by everything inside a locked Layer, that makes it refuse all Commands until it is unlocked.
_Avoid_: Freeze, protect

**Pin** (pinned to the Canvas):
A setting on an Object that makes it refuse to be moved or transformed while its shape and settings stay editable. Every new Object starts with it off. In code and the file it is still called the move lock (`move_locked`, `SetMoveLocked`).
_Avoid_: Move lock, Position lock

**Session**:
One Map open for editing, with its History, Selection, active Group and Map file (`starscript-session`, ADR 0029). StarScript Desktop's editor holds one, and the StarScript CLI and MCP server will each hold one too.
_Avoid_: Document, editing context

**Selection**:
The Objects the user currently has picked in the editor. It is part of the Session, not of the Map, and Commands never refer to it.
_Avoid_: Focus, active objects

### Tabs

**Tab**:
One open Map in the window, with its own editor, unsaved-changes state and view. Asset packs, Recent files and the export dialog are shared by all tabs and act on the active one. A Tab can be dragged along the strip to reorder it; tabs do not pop out into windows of their own. The Asset picker opens over the window as a modal: picking an Asset arms the Stamp tool and closes it.
_Avoid_: Window, project

**Home tab**:
The tab that shows the map browser, also called the Home page or start page in the new-tab flow. It is not a Map and has no Canvas.
_Avoid_: Launcher

**Document**:
An internal term for one open Map file together with its saved revision (`Document`, `document()`). It is never shown in the UI; say Map or Tab there.
_Avoid_: Project

### Saving

**Map file**:
The single `.ssmap` file that stores one Map together with every Asset and font it uses, so it opens identically anywhere.
_Avoid_: Project file, save file

**Recovery journal**:
The record of edits made since the last save, kept beside a Map file so that work survives a crash.
_Avoid_: Autosave file, backup, swap file

### Labels

**Label**:
An Object that places text on a Map, sized in Canvas units so it is part of the picture.
_Avoid_: Text, caption, annotation

**Label style**:
A named set of typography and color settings stored in a Map, such as "Realm" or "City". Each Label uses one and may override any of its settings.
_Avoid_: Text style, font preset, class

**Label box**:
A box drawn behind a Label's text: a rectangle, a rounded rectangle or a banner with folded ends, with its own padding, fill and outline. Set on a Label style, and overridable per Label. None by default.
_Avoid_: Text box, background, plate, cartouche

**Baseline**:
The line a Label's text sits on: straight, an arc (its arch) or a curve through points. Text longer than a curve runs on past its ends.
_Avoid_: Text path, guide

## Accepted wording

Ordinary English that is not a domain term, so it stays as it is:

- "items" in messages about a Selection that can mix Layers and Objects ("3 items will be deleted").
- "Edit" as the verb in Undo step names such as "Edit Label" and "Edit Stamp".
