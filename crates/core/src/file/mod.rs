//! The Map file: a self-contained SQLite database (ADR 0005).
//!
//! Tables:
//!
//! - `meta (key, value)`: `format_version` (`"major.minor"`), `save_generation` (a UUID), the
//!   `canvas` and the Map-wide `defaults` as JSON, and a `preview` PNG at most [`PREVIEW_SIZE`] pixels on its longer side.
//! - `nodes (id, parent, ord, kind, props, geometry)`: one row per Group and Object. `id` and
//!   `parent` are 16-byte UUIDs, and `parent` is NULL for a top-level Group or Object. `ord` is the
//!   index among siblings, 0 drawing lowest. `kind` is the Object kind, or `layer` for a Group
//!   (its name before ADR 0018). `props` is the node as JSON without its outline, and
//!   `geometry` is the outline of a Landmass or Lake as a binary blob (see `blob.rs`). A River
//!   has no blob.
//!
//! - `blobs (hash, data)` and `embedded (kind, key, props)`: the Assets and fonts the Map
//!   embeds (see `embed.rs`). Added in format 1.1; a 1.0 file gains them on its next save.
//!   Format 1.2 adds the Label styles to the Map defaults; older files get the default style.
//!   Format 1.3 adds the `export_settings` meta key (JSON); older files get the defaults.
//!   Format 1.4 adds the optional `arch` to Labels and Label styles; older files get no arch.
//!   Format 1.5 adds the optional `background` block to the Canvas; older files get the default.
//!   Format 1.9 adds the optional `template` (the name of the template the Map was made from) to the Canvas.
//!   Format 1.10 adds the `boards` meta key (JSON): the primary board's id and every board in
//!   order, each with its id, name, size, origin and background. `canvas` keeps a copy of the
//!   primary board for readers that know only one; a file without `boards` opens as one board.
//!   Format 1.11 adds River Objects (`kind` `river`): their props hold the path, and their
//!   outline is generated from it on open, so they have no `geometry` blob.
//!   Format 1.12 adds the optional `pinned` to Group props: a pinned Group pins everything
//!   inside it to the Canvas, as an Object's `move_locked` does. Older files have none.
//!   Format 1.13 adds the optional `fill_style` to Landmass props: an optional `grain` and an
//!   optional `mottle`. A Landmass without it is flat, so older files open unchanged (ADR 0015).
//!   Format 1.14 adds the optional `glow` and `lines` to a Shore style (in a Landmass or Lake's
//!   `shore` and in the Map defaults). A Shore style without them draws neither (ADR 0016).
//!   Format 1.15 adds the optional `fill_style` to the Map defaults, and a Landmass's own
//!   `fill_style` becomes an override of it. A file without the default has a flat one (ADR 0015).
//!   Format 1.16 adds the optional `taper`, `variation` and `seed` to a Shore style's `lines`.
//!   Lines without them are even, whole and full width, as before (ADR 0016).
//!   Format 1.17 adds the optional `waves` (wave marks over open water) to a Shore style. A Shore
//!   style without it draws none (ADR 0016).
//!   Format 1.18 adds the optional `texture` (an Asset id, `amount` and `scale`) to a Fill style.
//!   A Fill style without it has no texture (ADR 0015).
//!   Format 1.19 adds the optional `strokes` meta key (JSON): the paint strokes in drawing order,
//!   each with its id, points, color, size, softness, opacity and `erase`. It is left out while
//!   there are none, so older files open with no paint (ADR 0017). Paint has since been removed
//!   (ADR 0026): a file's `strokes` is ignored without being checked, and the next save removes
//!   it.
//!   Format 1.20 allows an Object at the top level, with a NULL `parent` (ADR 0018), and adds
//!   the optional `visible` and `opacity` to Object props. Older files have neither and open
//!   unchanged; an older app cannot open a Map with a top-level Object.
//!   Format 1.21 adds the optional `brush_settings` meta key (JSON): the settings of each mode
//!   of the Land Brush, the Lake Brush and the Paint tool. Older files get the defaults
//!   (ADR 0020). The Paint tool's `paint_color`, `painting` and `erasing` are ignored since it
//!   was removed (ADR 0026), and the next save leaves them out.
//!   Format 1.22 adds the optional `preset` to a Shore style (in a Landmass or Lake's props or
//!   the Map defaults): the name of the Shore preset last picked. Older files have none.
//!   Format 1.23 adds the optional `attached` to an Object's props: the Object is attached to
//!   the Layer below it, as a Group can be (ADR 0018). Older files have none attached.
//!   Format 1.24 adds the optional `roughness_origin` to a Landmass or Lake's props: the point
//!   its Roughness is measured from, kept once an edit moves the outline's first vertex
//!   (ADR 0002). Older files have none and measure from the first vertex, as before.
//!   Format 1.25 adds the optional `length_spread` to a Shore style's `lines`: how far the
//!   water lines' lengths spread below their length. Older files have 0.
//!   Format 1.26 adds the optional `falloff` to a Shore style's `shading` and `glow`: how each
//!   fades, from linear to soft. Older files read the fade they were drawn with (ADR 0023).
//!   Format 1.27 adds the optional `leagues` to the Canvas's and boards' `scale`: a scale in
//!   leagues, written beside the same distance in miles, which older apps read instead.
//!   Format 1.28 adds the optional `grain`, `grain_size`, `vignette`, `vignette_color`,
//!   `vignette_width` and `stains` to a background's `texture`: a fine paper speckle, a tint
//!   towards the edges and faint stain lines. Older files have none of them.
//!   Format 1.29 adds the optional `style` to a background's `texture`: `mottled`, or `paper`
//!   for an aged-paper look drawn from the same settings. Older files are `mottled`.
//!   Format 1.30 adds the optional `seed` to a background's `texture`: which of countless
//!   sheets its noise draws, so two Maps with the same settings still differ. Older files
//!   have 0, the sheet they were drawn with.
//!   Format 1.31 adds the optional `hug` and `wobble` to a Shore style's `lines` (water lines
//!   that hug the coast), `bands` to its `shading` (a stepped shade) and `cloudy` to a Fill
//!   style's `mottle` (soft clouds, not patches). Older files have 0, 0, 0 and patches, and
//!   look as they did.
//!   Format 1.32 adds the `clouds` style to a background's `texture`, with the optional
//!   `cloud_detail`, `cloud_coverage`, `vignette_corners` and `vignette_mottle` it reads, and
//!   the optional `waves` to a background: rows of small wave marks drawn over the water.
//!   Older files have none, and look as they did.
//!   Format 1.33 adds the optional `curve` to Labels: points the text follows (ADR 0031).
//!   Older files have none.
//!   Format 1.34 adds Grid Objects (`kind` `grid`): their props hold the Grid's settings and
//!   they have no `geometry` blob (ADR 0032). A Grid with settings out of range is damage.
//!   Format 1.35 adds the optional `reference_image` meta key (JSON: its position, scale and
//!   opacity) and `reference_image_data` (the PNG or JPEG bytes): the picture the user traces
//!   over (ADR 0030). A Map without one has neither.
//!   Format 1.36 adds Path Objects (`kind` `path`): their props hold the points, whether the
//!   Path is closed, and its Path style. They have no `geometry` blob (ADR 0033).
//!   Format 1.37 adds Frame Objects (`kind` `frame`): their props hold the Frame's settings,
//!   their `membership` is the board they frame, and they have no `geometry` blob (ADR 0034).
//!   Format 1.38 adds Windrose Objects (`kind` `windrose`): their props hold the Windrose's
//!   settings and they have no `geometry` blob (ADR 0035). One out of range is damage.
//!   Format 1.39 adds Scale bar Objects (`kind` `scale_bar`): their props hold the bar's
//!   settings and they have no `geometry` blob (ADR 0036). Settings out of range are damage.
//!   Format 1.40 adds `label_box` to Label styles and the optional `label_box` override to
//!   Labels: the box or banner drawn behind the text (ADR 0038).
//!   Format 1.41 adds the Map-wide River color and Path style to the `defaults` meta key
//!   (`river_fill`, `path_style`), which Map themes set (ADR 0039).
//!   Format 1.42 removes Frame Objects and adds the optional `frame` meta key (JSON): the
//!   settings of the one Frame, around the Canvas (ADR 0041). Settings out of range are damage.
//!   Format 1.43 removes Grid Objects and adds the optional `grid` meta key (JSON): the settings
//!   of the one Grid, over the whole Map, with `shown` and `draws` (ADR 0042). Settings out of
//!   range are damage.
//!   Format 1.6 stores Groups: Groups nested inside Groups, with `parent` pointing at the
//!   enclosing Group. There is no compatibility with older files.
//!
//! Saves are incremental: only rows whose node changed are written, inside one SQLite
//! transaction, so a crash mid-save leaves the previous save intact. Save As and new files
//! are written beside the destination and renamed over it, for the same reason.
//!
//! Between saves, a Recovery journal beside the file records the Ops applied since (see
//! [`Journal`]).
//!
//! Rows, meta keys, columns and tables this version doesn't know are left alone, and unknown
//! JSON fields ride along in each object's [`Extra`](crate::Extra), so a file from a newer
//! minor format version round-trips without loss.

mod blob;
mod embed;
mod journal;
mod migrate;
mod nodes;
mod reference;
mod settings;
mod sqlite;

pub use blob::BlobError;
pub use journal::{Journal, JournalBase, JournalError, Recovered, recovery_path, remove_journal};

/// Decodes the outline blob of a Landmass or Lake as stored in a Map file. Only for the fuzz
/// targets in `fuzz/`; the file reader calls the decoder itself.
#[cfg(feature = "fuzzing")]
pub fn decode_outline_blob(bytes: &[u8]) -> Result<crate::MultiPolygon, BlobError> {
    blob::decode(bytes)
}
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::brush_settings::BrushSettings;
use crate::export::ExportSettings;
use crate::frame::Frame;
use crate::grid::Grid;
use crate::id::Id;
use crate::map::{Board, Canvas, Map, MapDefaults, MapView};
use crate::reference::ReferenceImage;

use nodes::{SavedRow, read_nodes, write_nodes};
use sqlite::{configure, connect, read_meta, read_version, write_meta};

/// The format this version writes. A minor bump only adds optional fields; a major bump is
/// anything else, and needs a migration.
pub const FORMAT_VERSION: FormatVersion = FormatVersion {
    major: 1,
    minor: 43,
};

/// What the `boards` meta key holds.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct BoardsMeta {
    /// The id of the primary board.
    primary: Id,
    /// Every board in order, the primary included.
    boards: Vec<Board>,
}

impl BoardsMeta {
    fn of(map: &Map) -> Self {
        Self {
            primary: map.primary_board(),
            boards: map.boards().to_vec(),
        }
    }
}

/// The longer side of the preview image stored in every save, in pixels.
pub const PREVIEW_SIZE: u32 = 512;

/// `PRAGMA application_id` of every Map file: "SSMP".
const APPLICATION_ID: i32 = 0x5353_4d50;

const SCHEMA: &str = "
    CREATE TABLE meta (
        key TEXT PRIMARY KEY NOT NULL,
        value
    );
    CREATE TABLE nodes (
        id BLOB PRIMARY KEY NOT NULL,
        parent BLOB,
        ord INTEGER NOT NULL,
        kind TEXT NOT NULL,
        props TEXT NOT NULL,
        geometry BLOB
    );
    CREATE INDEX nodes_by_parent ON nodes (parent, ord);
";

/// A Map file version, written as `major.minor`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct FormatVersion {
    /// The major version. A newer major version cannot be opened.
    pub major: u32,
    /// The minor version. Newer minor versions open, keeping what they add.
    pub minor: u32,
}

impl fmt::Display for FormatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

impl FromStr for FormatVersion {
    type Err = ();

    fn from_str(s: &str) -> Result<Self, ()> {
        let (major, minor) = s.split_once('.').ok_or(())?;
        Ok(Self {
            major: major.parse().map_err(|_| ())?,
            minor: minor.parse().map_err(|_| ())?,
        })
    }
}

/// Why a Map file could not be opened, saved or recovered.
#[derive(Debug, Error)]
pub enum FileError {
    /// Reading or writing the file failed.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// The file is not a StarScript Map file.
    #[error("this is not a StarScript Map file")]
    NotAMapFile,
    /// The file was saved by a newer major format version.
    #[error(
        "this Map was saved by a newer version of StarScript (file format {found}); this \
         version opens format {}.x and older",
        FORMAT_VERSION.major
    )]
    NewerMajor {
        /// The file's format version.
        found: FormatVersion,
    },
    /// The file's format version has no upgrade to the current one.
    #[error("this Map uses file format {found}, which this version can't upgrade")]
    NoMigration {
        /// The file's format version.
        found: FormatVersion,
    },
    /// The file's contents are not a valid Map.
    #[error("the Map file is damaged: {0}")]
    Damaged(String),
    /// A Landmass or Lake's outline could not be read.
    #[error("the Map file is damaged: the outline of {id} is unreadable")]
    Outline {
        /// The Landmass or Lake.
        id: Id,
        /// Why the outline is unreadable.
        #[source]
        source: BlobError,
    },
    /// A column holds a value of the wrong type.
    #[error("the Map file is damaged: a column holds the wrong type")]
    WrongColumnType(#[from] rusqlite::types::FromSqlError),
    /// The path is not valid Unicode.
    #[error("the file path must be valid Unicode: {0}")]
    PathNotUnicode(PathBuf),
    /// The database reported an error.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
}

/// What a save wrote, which shows that saves are incremental.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SaveStats {
    /// Rows written in full: new or changed nodes.
    pub written: usize,
    /// Rows whose node only changed place among its siblings.
    pub moved: usize,
    /// Rows removed because their node was deleted.
    pub deleted: usize,
}

/// An open Map file. It keeps the SQLite connection open and remembers what it last saved, so
/// the next save writes only what changed.
///
/// Every save must be given the Map this file was opened or last saved with, changed since
/// only by Ops: change tracking relies on that Map's node versions.
#[derive(Debug)]
pub struct MapFile {
    path: PathBuf,
    conn: Connection,
    /// The version written on save: ours, or a newer minor the file already had.
    version: FormatVersion,
    generation: Uuid,
    saved: HashMap<Id, SavedRow>,
    saved_canvas: Option<Canvas>,
    saved_boards: Option<BoardsMeta>,
    saved_defaults: Option<MapDefaults>,
    /// Whether the file had paint strokes when it was opened, which were left out (ADR 0026).
    dropped_paint: bool,
    saved_export: Option<ExportSettings>,
    saved_brushes: Option<BrushSettings>,
    saved_embedded: embed::SavedEmbedded,
    saved_reference: Option<ReferenceImage>,
    saved_frame: Option<Frame>,
    saved_grid: Option<Grid>,
    saved_revision: u64,
}

impl MapFile {
    /// Saves `map` as a new file at `path`, replacing any file there.
    pub fn create(
        path: impl AsRef<Path>,
        map: &Map,
        preview: Option<&[u8]>,
    ) -> Result<(Self, SaveStats), FileError> {
        let path = path.as_ref();
        save_via_temp(path, map, preview, |temp| {
            let conn = Connection::open(temp)?;
            configure(&conn)?;
            conn.pragma_update(None, "application_id", APPLICATION_ID)?;
            conn.execute_batch(SCHEMA)?;
            Ok(Self {
                path: temp.to_path_buf(),
                conn,
                version: FORMAT_VERSION,
                generation: Uuid::nil(),
                saved: HashMap::new(),
                saved_canvas: None,
                saved_boards: None,
                saved_defaults: None,
                dropped_paint: false,
                saved_export: None,
                saved_brushes: None,
                saved_embedded: Default::default(),
                saved_reference: None,
                saved_frame: None,
                saved_grid: None,
                saved_revision: 0,
            })
        })
    }

    /// Opens a Map file. Files from an older major version are upgraded in place, after a
    /// copy is kept as `<name>.v<major>.<minor>.bak`.
    pub fn open(path: impl AsRef<Path>) -> Result<(Self, Map), FileError> {
        Self::open_with(path.as_ref(), migrate::MIGRATIONS)
    }

    fn open_with(path: &Path, migrations: &[migrate::Migration]) -> Result<(Self, Map), FileError> {
        let mut conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let found = read_version(&conn)?;
        if found.major > FORMAT_VERSION.major {
            return Err(FileError::NewerMajor { found });
        }
        if found.major < FORMAT_VERSION.major {
            drop(conn);
            migrate::run(path, found, migrations)?;
            conn = connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        }
        let version = if found.major == FORMAT_VERSION.major {
            found.max(FORMAT_VERSION)
        } else {
            FORMAT_VERSION
        };

        let canvas_json: String = read_meta(&conn, "canvas")?
            .ok_or_else(|| FileError::Damaged("the Canvas is missing".into()))?;
        let canvas: Canvas = serde_json::from_str(&canvas_json)
            .map_err(|err| FileError::Damaged(format!("the Canvas: {err}")))?;
        // Absent from files saved before format 1.10: they have one board, the Canvas.
        let boards: Option<BoardsMeta> = match read_meta::<String>(&conn, "boards")? {
            Some(json) => Some(
                serde_json::from_str(&json)
                    .map_err(|err| FileError::Damaged(format!("the boards: {err}")))?,
            ),
            None => None,
        };
        // Absent from files saved before the Map had defaults.
        let defaults: MapDefaults = match read_meta::<String>(&conn, "defaults")? {
            Some(json) => serde_json::from_str(&json)
                .map_err(|err| FileError::Damaged(format!("the Map defaults: {err}")))?,
            None => MapDefaults::default(),
        };
        // Paint was removed (ADR 0026). A file's strokes are left out without being checked, so
        // damaged ones don't stop it opening; the next save deletes the key.
        let dropped_paint =
            read_meta::<String>(&conn, "strokes")?.is_some_and(|json| has_strokes(&json));
        // Absent from files saved before format 1.3.
        let export_settings: ExportSettings = match read_meta::<String>(&conn, "export_settings")? {
            Some(json) => serde_json::from_str(&json)
                .map_err(|err| FileError::Damaged(format!("the export settings: {err}")))?,
            None => ExportSettings::default(),
        };
        // Absent from files saved before format 1.21.
        let saved_brushes: BrushSettings = match read_meta::<String>(&conn, "brush_settings")? {
            Some(json) => serde_json::from_str(&json)
                .map_err(|err| FileError::Damaged(format!("the brush settings: {err}")))?,
            None => BrushSettings::default(),
        };
        // Saved as read, so the next save rewrites them if the Paint tool's fields went.
        let brush_settings = saved_brushes.clone().without_paint_tool();
        let generation = read_meta::<String>(&conn, "save_generation")?
            .and_then(|text| Uuid::parse_str(&text).ok())
            .unwrap_or_else(Uuid::nil);
        let (layers, saved) = read_nodes(&conn)?;
        let (embedded, saved_embedded) = embed::read(&conn)?;
        let saved_reference = reference::read(&conn)?;
        let saved_frame = settings::read::<Frame>(&conn)?;
        let saved_grid = settings::read::<Grid>(&conn)?;
        let map = Map::from_view(MapView {
            canvas: canvas.clone(),
            boards: boards.iter().flat_map(|b| b.boards.clone()).collect(),
            primary: boards.as_ref().map(|b| b.primary),
            defaults: defaults.clone(),
            layers,
            embedded,
            export_settings: export_settings.clone(),
            brush_settings,
            reference_image: saved_reference.clone(),
            frame: saved_frame.clone(),
            grid: saved_grid.clone(),
        })
        .map_err(|err| FileError::Damaged(err.to_string()))?;
        let file = Self {
            path: path.to_path_buf(),
            conn,
            version,
            generation,
            saved,
            saved_canvas: Some(canvas),
            saved_boards: boards,
            saved_defaults: Some(defaults),
            dropped_paint,
            saved_export: Some(export_settings),
            saved_brushes: Some(saved_brushes),
            saved_embedded,
            saved_reference,
            saved_frame,
            saved_grid,
            saved_revision: map.revision(),
        };
        Ok((file, map))
    }

    /// Writes what changed in `map` since the last save, as one transaction, and stamps a new
    /// save generation. A `preview` PNG replaces the stored one; without one, the stale
    /// preview is removed.
    #[allow(
        clippy::expect_used,
        reason = "a Canvas serialises; settings serialise; defaults serialise"
    )]
    pub fn save(&mut self, map: &Map, preview: Option<&[u8]>) -> Result<SaveStats, FileError> {
        let generation = Uuid::now_v7();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (stats, saved) = write_nodes(&tx, map, &self.saved)?;
        if self.saved_canvas.as_ref() != Some(map.canvas()) {
            let canvas = serde_json::to_string(map.canvas()).expect("a Canvas serialises");
            write_meta(&tx, "canvas", &canvas)?;
        }
        let boards = BoardsMeta::of(map);
        if self.saved_boards.as_ref() != Some(&boards) {
            let json = serde_json::to_string(&boards).expect("boards serialise");
            write_meta(&tx, "boards", &json)?;
        }
        if self.saved_export.as_ref() != Some(&map.export_settings) {
            let json = serde_json::to_string(&map.export_settings).expect("settings serialise");
            write_meta(&tx, "export_settings", &json)?;
        }
        if self.saved_brushes.as_ref() != Some(&map.brush_settings) {
            let json = serde_json::to_string(&map.brush_settings).expect("settings serialise");
            write_meta(&tx, "brush_settings", &json)?;
        }
        if self.saved_defaults.as_ref() != Some(map.defaults()) {
            let defaults = serde_json::to_string(map.defaults()).expect("defaults serialise");
            write_meta(&tx, "defaults", &defaults)?;
        }
        // Paint was removed (ADR 0026): a file that had it loses it on its next save.
        tx.execute("DELETE FROM meta WHERE key = 'strokes'", [])?;
        let saved_embedded = embed::write(&tx, map.embedded(), &self.saved_embedded)?;
        reference::write(&tx, map.reference_image(), self.saved_reference.as_ref())?;
        settings::write(&tx, map.frame(), self.saved_frame.as_ref())?;
        settings::write(&tx, map.grid(), self.saved_grid.as_ref())?;
        write_meta(&tx, "format_version", self.version.to_string())?;
        write_meta(&tx, "save_generation", generation.to_string())?;
        match preview {
            Some(png) => write_meta(&tx, "preview", png)?,
            None => {
                tx.execute("DELETE FROM meta WHERE key = 'preview'", [])?;
            }
        }
        tx.commit()?;

        self.saved = saved;
        self.saved_canvas = Some(map.canvas().clone());
        self.saved_boards = Some(boards);
        self.saved_defaults = Some(map.defaults().clone());
        self.saved_export = Some(map.export_settings.clone());
        self.saved_brushes = Some(map.brush_settings.clone());
        self.saved_embedded = saved_embedded;
        self.saved_reference = map.reference_image().cloned();
        self.saved_frame = map.frame().cloned();
        self.saved_grid = map.grid().cloned();
        self.generation = generation;
        self.saved_revision = map.revision();
        Ok(stats)
    }

    /// Saves a full copy of the file with `map`'s changes at `path`, which then becomes this
    /// file. Saving as the current path is a plain save.
    pub fn save_as(
        &mut self,
        path: impl AsRef<Path>,
        map: &Map,
        preview: Option<&[u8]>,
    ) -> Result<SaveStats, FileError> {
        let path = path.as_ref();
        if same_file(path, &self.path) {
            return self.save(map, preview);
        }
        let (copy, stats) = save_via_temp(path, map, preview, |temp| {
            // A byte-level copy of the last save keeps anything this version doesn't know.
            let target = temp
                .to_str()
                .ok_or_else(|| FileError::PathNotUnicode(temp.to_path_buf()))?;
            self.conn.execute("VACUUM INTO ?1", [target])?;
            Ok(Self {
                path: temp.to_path_buf(),
                conn: connect(temp, OpenFlags::SQLITE_OPEN_READ_WRITE)?,
                version: self.version,
                generation: self.generation,
                saved: self.saved.clone(),
                saved_canvas: self.saved_canvas.clone(),
                saved_boards: self.saved_boards.clone(),
                saved_defaults: self.saved_defaults.clone(),
                dropped_paint: self.dropped_paint,
                saved_export: self.saved_export.clone(),
                saved_brushes: self.saved_brushes.clone(),
                saved_embedded: self.saved_embedded.clone(),
                saved_reference: self.saved_reference.clone(),
                saved_frame: self.saved_frame.clone(),
                saved_grid: self.saved_grid.clone(),
                saved_revision: self.saved_revision,
            })
        })?;
        *self = copy;
        Ok(stats)
    }

    /// The path of the open file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The id stamped by the last save. The Recovery journal records it.
    pub fn save_generation(&self) -> Uuid {
        self.generation
    }

    /// The format version this file is saved as.
    pub fn format_version(&self) -> FormatVersion {
        self.version
    }

    /// Whether the file had paint when it was opened. Paint is no longer supported, so it was
    /// left out of the Map (ADR 0026).
    pub fn dropped_paint(&self) -> bool {
        self.dropped_paint
    }

    /// [`Map::revision`] at the last save or open, to tell whether the Map has unsaved changes.
    pub fn saved_revision(&self) -> u64 {
        self.saved_revision
    }
}

/// Reads the preview PNG of a Map file without opening the Map, as for a recent-files list.
pub fn read_preview(path: impl AsRef<Path>) -> Result<Option<Vec<u8>>, FileError> {
    let conn = connect(path.as_ref(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    read_version(&conn)?;
    read_meta(&conn, "preview")
}

/// Reads the Canvas of a Map file without opening the Map, as for a Map browser's size label.
pub fn read_canvas(path: impl AsRef<Path>) -> Result<Canvas, FileError> {
    let conn = connect(path.as_ref(), OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    read_version(&conn)?;
    let json: String = read_meta(&conn, "canvas")?
        .ok_or_else(|| FileError::Damaged("the Canvas is missing".into()))?;
    serde_json::from_str(&json).map_err(|err| FileError::Damaged(format!("the Canvas: {err}")))
}

/// Whether a file's `strokes` meta key holds any paint strokes. Text that isn't a list of
/// strokes still had some, so it counts.
fn has_strokes(json: &str) -> bool {
    serde_json::from_str::<Vec<serde::de::IgnoredAny>>(json)
        .map_or(true, |strokes| !strokes.is_empty())
}

/// Writes a file at a temporary path beside `path` with `prepare` and a save, then renames
/// it over `path`, so a crash never leaves a half-written file there.
fn save_via_temp(
    path: &Path,
    map: &Map,
    preview: Option<&[u8]>,
    prepare: impl FnOnce(&Path) -> Result<MapFile, FileError>,
) -> Result<(MapFile, SaveStats), FileError> {
    let mut name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("the path has no file name"))?
        .to_os_string();
    name.push(".saving");
    let temp = path.with_file_name(name);
    remove_if_present(&temp)?;

    let written = prepare(&temp).and_then(|mut file| {
        let stats = file.save(map, preview)?;
        Ok((file, stats))
    });
    let (file, stats) = match written {
        Ok(written) => written,
        Err(err) => {
            let _ = remove_if_present(&temp);
            return Err(err);
        }
    };
    // Close the connection first: Windows can't rename an open file.
    let MapFile {
        conn,
        version,
        generation,
        saved,
        saved_canvas,
        saved_boards,
        saved_defaults,
        dropped_paint,
        saved_export,
        saved_brushes,
        saved_embedded,
        saved_reference,
        saved_frame,
        saved_grid,
        saved_revision,
        ..
    } = file;
    conn.close().map_err(|(_, err)| err)?;
    if let Err(err) = std::fs::rename(&temp, path) {
        let _ = remove_if_present(&temp);
        return Err(err.into());
    }
    let file = MapFile {
        path: path.to_path_buf(),
        conn: connect(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?,
        version,
        generation,
        saved,
        saved_canvas,
        saved_boards,
        saved_defaults,
        dropped_paint,
        saved_export,
        saved_brushes,
        saved_embedded,
        saved_reference,
        saved_frame,
        saved_grid,
        saved_revision,
    };
    Ok((file, stats))
}

fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err),
        _ => Ok(()),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
