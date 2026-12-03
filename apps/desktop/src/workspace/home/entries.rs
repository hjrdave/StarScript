//! The Maps Home lists: which ones, in what order, with what text beside them. Plain data and
//! functions, tested without a window.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use eframe::egui;

use crate::folders::Scan;

/// Which Maps the main area lists.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum View {
    /// Every Map file the app knows of: the recent ones and those in the added folders.
    #[default]
    All,
    /// The recently opened Maps, newest first.
    Recent,
    /// The Maps open in tabs, including those never saved.
    OpenTabs,
    /// The Map files in the added folder with this index.
    Folder(usize),
    /// The installed Asset packs, not a list of Maps.
    Packs,
}

impl View {
    pub(crate) fn title(self) -> &'static str {
        match self {
            View::All => "All maps",
            View::Recent => "Recent",
            View::OpenTabs => "Open in tabs",
            View::Folder(_) => "Folder",
            View::Packs => "Asset packs",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Sort {
    #[default]
    LastEdited,
    Name,
}

impl Sort {
    pub(super) fn label(self) -> &'static str {
        match self {
            Sort::LastEdited => "Last edited",
            Sort::Name => "Name",
        }
    }
}

/// One Map in a list.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Entry {
    /// `None` for a Map never saved.
    pub path: Option<PathBuf>,
    pub name: String,
    /// The file's modified time.
    pub modified: Option<SystemTime>,
    /// The Canvas size in pixels, once known.
    pub canvas: Option<(u32, u32)>,
    /// The index of the tab showing this Map, if open.
    pub tab: Option<usize>,
    /// The file is gone.
    pub missing: bool,
}

impl Entry {
    pub(crate) fn is_open(&self) -> bool {
        self.tab.is_some()
    }
}

/// What reading a Map file's header gives, kept with its thumbnail.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Info {
    pub modified: Option<SystemTime>,
    pub canvas: Option<(u32, u32)>,
    pub missing: bool,
}

/// Reads what the list shows of the Map file at `path`, and its preview image. Reads only the
/// file's header, never the Map.
pub(crate) fn read_info(path: &Path) -> (Info, Option<egui::ColorImage>) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (
            Info {
                missing: true,
                ..Info::default()
            },
            None,
        );
    };
    let canvas = starscript_core::file::read_canvas(path)
        .ok()
        .map(|canvas| (canvas.width, canvas.height));
    let info = Info {
        modified: meta.modified().ok(),
        canvas,
        missing: false,
    };
    (info, read_thumbnail(path))
}

fn read_thumbnail(path: &Path) -> Option<egui::ColorImage> {
    let png = starscript_core::file::read_preview(path).ok()??;
    let image =
        starscript_render::raster::decode_png(&png, crate::recent::MAX_PREVIEW_SIDE).ok()?;
    let size = [image.width() as usize, image.height() as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(
        size,
        image.as_raw(),
    ))
}

/// A Map open in a tab, as the list needs to know it.
#[derive(Clone, Debug)]
pub(crate) struct OpenTab {
    pub path: Option<PathBuf>,
    pub name: String,
    pub canvas: (u32, u32),
    /// A blank new tab: it is no Map yet, so no list shows it.
    pub blank: bool,
}

/// The known Maps, in the order the app remembers them, with the tab each is open in.
pub(crate) fn known_entries(
    recent: &[PathBuf],
    tabs: &[OpenTab],
    info: impl Fn(&Path) -> Info,
) -> Vec<Entry> {
    recent
        .iter()
        .map(|path| {
            let info = info(path);
            Entry {
                path: Some(path.clone()),
                name: file_name(path),
                modified: info.modified,
                canvas: info.canvas,
                tab: tab_of(path, tabs),
                missing: info.missing,
            }
        })
        .collect()
}

/// One entry per tab, in tab order.
pub(crate) fn open_entries(tabs: &[OpenTab], info: impl Fn(&Path) -> Info) -> Vec<Entry> {
    tabs.iter()
        .enumerate()
        .filter(|(_, tab)| !tab.blank)
        .map(|(index, tab)| {
            let info = tab.path.as_deref().map(&info).unwrap_or_default();
            Entry {
                path: tab.path.clone(),
                name: tab
                    .path
                    .as_deref()
                    .map_or_else(|| tab.name.clone(), file_name),
                modified: info.modified,
                canvas: Some(tab.canvas),
                tab: Some(index),
                missing: false,
            }
        })
        .collect()
}

/// A folder added to Home, with the Map files its last scan found.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Folder {
    pub path: PathBuf,
    /// The folder's own name, as the rail shows it.
    pub name: String,
    /// Its Maps, by name; `None` until the first scan is back.
    pub maps: Option<Vec<Entry>>,
    /// The folder is gone, or can't be read.
    pub missing: bool,
}

impl Folder {
    /// How many Map files it has, once scanned.
    pub(crate) fn count(&self) -> Option<usize> {
        self.maps.as_ref().map(Vec::len)
    }
}

/// The folder at `path` as `scan` found it (`None` while it is first being scanned), each of
/// its Maps with the tab it is open in.
pub(crate) fn folder_entries(
    path: &Path,
    scan: Option<&Scan>,
    tabs: &[OpenTab],
    info: impl Fn(&Path) -> Info,
) -> Folder {
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    );
    // A scan gives canonical paths, so each tab's path is made canonical once, not each Map's.
    let open: Vec<(usize, PathBuf)> = tabs
        .iter()
        .enumerate()
        .filter_map(|(index, tab)| tab.path.as_deref().map(|path| (index, canonical(path))))
        .collect();
    let (maps, missing) = match scan {
        None => (None, false),
        Some(Scan::Missing) => (Some(Vec::new()), true),
        Some(Scan::Found(files)) => {
            let maps = files
                .iter()
                .map(|file| {
                    let info = info(file);
                    Entry {
                        path: Some(file.clone()),
                        name: file_name(file),
                        modified: info.modified,
                        canvas: info.canvas,
                        tab: open
                            .iter()
                            .find(|(_, open)| open == file)
                            .map(|&(index, _)| index),
                        missing: info.missing,
                    }
                })
                .collect();
            (Some(maps), false)
        }
    };
    Folder {
        path: path.to_path_buf(),
        name,
        maps,
        missing,
    }
}

/// Every Map file the app knows of: the recent ones (`known`), then those in each folder that
/// no earlier list has, so a Map that is both recent and in a folder is listed once.
pub(crate) fn all_entries(known: &[Entry], folders: &[Folder]) -> Vec<Entry> {
    let mut seen: HashSet<PathBuf> = known
        .iter()
        .filter_map(|entry| entry.path.as_deref())
        .flat_map(|path| [path.to_path_buf(), canonical(path)])
        .collect();
    let mut all = known.to_vec();
    for entry in folders.iter().filter_map(|f| f.maps.as_ref()).flatten() {
        if let Some(path) = &entry.path
            && seen.insert(path.clone())
        {
            all.push(entry.clone());
        }
    }
    all
}

fn canonical(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn tab_of(path: &Path, tabs: &[OpenTab]) -> Option<usize> {
    let wanted = canonical(path);
    tabs.iter().position(|tab| {
        tab.path
            .as_deref()
            .is_some_and(|open| open == path || canonical(open) == wanted)
    })
}

/// The Map's name: its file name without the extension.
fn file_name(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// The numbers beside the list names in the left rail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Counts {
    pub all: usize,
    pub recent: usize,
    pub open: usize,
}

/// The lists of Maps the views choose from.
#[derive(Clone, Copy)]
pub(crate) struct Lists<'a> {
    /// The recently opened Maps, in the app's order.
    pub recent: &'a [Entry],
    /// Every Map file the app knows of (see [`all_entries`]).
    pub all: &'a [Entry],
    /// One per tab.
    pub open: &'a [Entry],
    pub folders: &'a [Folder],
}

impl Lists<'_> {
    pub(crate) fn counts(&self) -> Counts {
        Counts {
            all: self.all.len(),
            recent: self.recent.len(),
            open: self.open.len(),
        }
    }
}

/// The entries `view` lists, whose name contains `query` (ignoring case), in `sort` order.
/// Recent keeps the app's own order, newest first.
pub(crate) fn select<'a>(view: View, lists: &Lists<'a>, query: &str, sort: Sort) -> Vec<&'a Entry> {
    let source: &[Entry] = match view {
        View::OpenTabs => lists.open,
        View::All => lists.all,
        View::Recent => lists.recent,
        View::Folder(index) => lists
            .folders
            .get(index)
            .and_then(|folder| folder.maps.as_deref())
            .unwrap_or_default(),
        View::Packs => &[],
    };
    let query = query.trim().to_lowercase();
    let mut entries: Vec<&Entry> = source
        .iter()
        .filter(|entry| query.is_empty() || entry.name.to_lowercase().contains(&query))
        .collect();
    if view != View::Recent {
        match sort {
            // Newest first; Maps with no file time (never saved) last.
            Sort::LastEdited => entries.sort_by_key(|entry| std::cmp::Reverse(entry.modified)),
            Sort::Name => entries.sort_by_key(|entry| entry.name.to_lowercase()),
        }
    }
    entries
}

/// "Edited 2 hours ago".
pub(crate) fn edited_ago(now: SystemTime, then: SystemTime) -> String {
    format!("Edited {}", time_ago(now, then))
}

/// How long before `now` the file time `then` was, like "2 hours ago" or "just now". The
/// Home tab's cards and the Recovery dialog both word times this way.
pub(crate) fn time_ago(now: SystemTime, then: SystemTime) -> String {
    let seconds = now.duration_since(then).unwrap_or_default().as_secs();
    let plural = |n: u64, unit: &str| {
        if n == 1 {
            format!("1 {unit} ago")
        } else {
            format!("{n} {unit}s ago")
        }
    };
    match seconds {
        0..60 => "just now".into(),
        60..3600 => plural(seconds / 60, "minute"),
        3600..86_400 => plural(seconds / 3600, "hour"),
        86_400..2_592_000 => plural(seconds / 86_400, "day"),
        2_592_000..31_536_000 => plural(seconds / 2_592_000, "month"),
        _ => plural(seconds / 31_536_000, "year"),
    }
}

/// "4096 × 3072 px".
pub(crate) fn size_label((width, height): (u32, u32)) -> String {
    format!("{width} × {height} px")
}

#[cfg(test)]
mod tests {
    use super::*;
    use starscript_core::file::MapFile;
    use starscript_core::{Canvas, DistanceUnit, Map, Scale};
    use std::time::Duration;

    fn entry(name: &str, age: Option<u64>, tab: Option<usize>) -> Entry {
        Entry {
            path: Some(PathBuf::from(format!("/maps/{name}.ssmap"))),
            name: name.into(),
            modified: age.map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 - s)),
            canvas: Some((100, 100)),
            tab,
            missing: false,
        }
    }

    /// `known` as both the recent and the All list, with no folders.
    fn lists<'a>(known: &'a [Entry], open: &'a [Entry]) -> Lists<'a> {
        Lists {
            recent: known,
            all: known,
            open,
            folders: &[],
        }
    }

    fn names(entries: &[&Entry]) -> Vec<String> {
        entries.iter().map(|e| e.name.clone()).collect()
    }

    /// Known in the app's order: Delta (newest opened), then Alpha, then Charlie.
    fn known() -> Vec<Entry> {
        vec![
            entry("Delta", Some(500), None),
            entry("alpha", Some(10), Some(0)),
            entry("Charlie", Some(900), None),
        ]
    }

    #[test]
    fn last_edited_lists_the_newest_file_first_and_name_ignores_case() {
        let known = known();
        let by_time = select(View::All, &lists(&known, &[]), "", Sort::LastEdited);
        assert_eq!(names(&by_time), ["alpha", "Delta", "Charlie"]);
        let by_name = select(View::All, &lists(&known, &[]), "", Sort::Name);
        assert_eq!(names(&by_name), ["alpha", "Charlie", "Delta"]);
    }

    #[test]
    fn recent_keeps_the_apps_order_whatever_the_sort() {
        let known = known();
        let recent = select(View::Recent, &lists(&known, &[]), "", Sort::Name);
        assert_eq!(names(&recent), ["Delta", "alpha", "Charlie"]);
    }

    #[test]
    fn search_filters_by_name_ignoring_case_and_spaces_around() {
        let known = known();
        let found = select(View::All, &lists(&known, &[]), "  AL ", Sort::Name);
        assert_eq!(names(&found), ["alpha"]);
        assert!(select(View::All, &lists(&known, &[]), "zzz", Sort::Name).is_empty());
    }

    #[test]
    fn never_saved_maps_sort_after_saved_ones() {
        let mut open = vec![
            entry("Untitled", None, Some(1)),
            entry("Isle", Some(5), Some(0)),
        ];
        open[0].path = None;
        let listed = select(View::OpenTabs, &lists(&[], &open), "", Sort::LastEdited);
        assert_eq!(names(&listed), ["Isle", "Untitled"]);
    }

    #[test]
    fn counts_include_never_saved_tabs() {
        let known = known();
        let tabs = [
            OpenTab {
                path: None,
                name: "Untitled".into(),
                canvas: (256, 256),
                blank: false,
            },
            OpenTab {
                path: Some("/maps/alpha.ssmap".into()),
                name: "alpha.ssmap".into(),
                canvas: (100, 100),
                blank: false,
            },
        ];
        let open = open_entries(&tabs, |_| Info::default());
        let counts = lists(&known, &open).counts();
        assert_eq!((counts.all, counts.recent, counts.open), (3, 3, 2));
        assert_eq!(open[0].name, "Untitled");
        assert_eq!(open[0].canvas, Some((256, 256)));
        assert_eq!(open[1].name, "alpha");
    }

    #[test]
    fn a_blank_tab_is_in_no_list() {
        let tabs = [
            OpenTab {
                path: None,
                name: "New Tab".into(),
                canvas: (1, 1),
                blank: true,
            },
            OpenTab {
                path: Some("/maps/alpha.ssmap".into()),
                name: "alpha.ssmap".into(),
                canvas: (100, 100),
                blank: false,
            },
        ];
        let open = open_entries(&tabs, |_| Info::default());
        assert_eq!(open.len(), 1);
        // The index is the tab's own, so Focus reaches the right tab.
        assert_eq!(open[0].tab, Some(1));
    }

    #[test]
    fn a_known_map_open_in_a_tab_is_marked_with_its_tab() {
        let recent = [
            PathBuf::from("/maps/a.ssmap"),
            PathBuf::from("/maps/b.ssmap"),
        ];
        let tabs = [
            OpenTab {
                path: None,
                name: "Untitled".into(),
                canvas: (1, 1),
                blank: false,
            },
            OpenTab {
                path: Some("/maps/b.ssmap".into()),
                name: "b.ssmap".into(),
                canvas: (1, 1),
                blank: false,
            },
        ];
        let known = known_entries(&recent, &tabs, |_| Info::default());
        assert_eq!(known[0].tab, None);
        assert!(!known[0].is_open());
        assert_eq!(known[1].tab, Some(1));
        assert!(known[1].is_open());
    }

    #[test]
    fn edited_times_read_naturally() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000_000);
        let ago = |s| edited_ago(now, now - Duration::from_secs(s));
        assert_eq!(ago(5), "Edited just now");
        assert_eq!(ago(60), "Edited 1 minute ago");
        assert_eq!(ago(2 * 3600 + 5), "Edited 2 hours ago");
        assert_eq!(ago(86_400), "Edited 1 day ago");
        assert_eq!(ago(3 * 2_592_000), "Edited 3 months ago");
        // A file time in the future is not "negative".
        assert_eq!(
            edited_ago(now, now + Duration::from_secs(60)),
            "Edited just now"
        );
    }

    #[test]
    fn the_size_label_gives_the_canvas_in_pixels() {
        assert_eq!(size_label((4096, 3072)), "4096 × 3072 px");
    }

    #[test]
    fn info_reads_the_canvas_and_time_of_a_map_file_written_here() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Isle.ssmap");
        let canvas = Canvas::new(640, 480, Scale::new(1.0, DistanceUnit::Miles));
        MapFile::create(&path, &Map::new(canvas), None).unwrap();
        let (info, image) = read_info(&path);
        assert_eq!(info.canvas, Some((640, 480)));
        assert!(info.modified.is_some());
        assert!(!info.missing);
        assert!(image.is_none(), "no preview was stored");

        let (gone, _) = read_info(&dir.path().join("gone.ssmap"));
        assert!(gone.missing);
        assert_eq!(gone.canvas, None);
    }

    /// A folder with two Map files and another file, scanned the way Home scans it.
    fn folder_with_two_maps(dir: &Path) -> (PathBuf, Scan) {
        let folder = dir.join("Maps");
        std::fs::create_dir(&folder).unwrap();
        let canvas = Canvas::new(64, 64, Scale::new(1.0, DistanceUnit::Miles));
        for name in ["Isle.ssmap", "Coast.ssmap"] {
            MapFile::create(folder.join(name), &Map::new(canvas.clone()), None).unwrap();
        }
        std::fs::write(folder.join("notes.txt"), b"not a Map").unwrap();
        let scan = crate::folders::scan(&folder);
        (folder, scan)
    }

    #[test]
    fn a_folder_lists_its_two_map_files_and_counts_them() {
        let dir = tempfile::tempdir().unwrap();
        let (path, scan) = folder_with_two_maps(dir.path());
        let folder = folder_entries(&path, Some(&scan), &[], |_| Info::default());
        assert_eq!(folder.name, "Maps");
        assert_eq!(folder.count(), Some(2));
        assert!(!folder.missing);
        let folders = [folder];
        let lists = Lists {
            recent: &[],
            all: &[],
            open: &[],
            folders: &folders,
        };
        let listed = select(View::Folder(0), &lists, "", Sort::Name);
        assert_eq!(names(&listed), ["Coast", "Isle"]);
        // Search works there as anywhere.
        let found = select(View::Folder(0), &lists, "isl", Sort::Name);
        assert_eq!(names(&found), ["Isle"]);
        // A folder that isn't there lists nothing.
        assert!(select(View::Folder(5), &lists, "", Sort::Name).is_empty());
    }

    #[test]
    fn a_folder_still_being_scanned_has_no_count_and_a_gone_one_is_missing() {
        let pending = folder_entries(Path::new("/maps"), None, &[], |_| Info::default());
        assert_eq!(pending.count(), None);
        assert!(!pending.missing);
        let gone = folder_entries(Path::new("/maps"), Some(&Scan::Missing), &[], |_| {
            Info::default()
        });
        assert!(gone.missing);
        assert_eq!(gone.count(), Some(0));
    }

    #[test]
    fn all_maps_lists_a_map_both_recent_and_in_a_folder_once() {
        let dir = tempfile::tempdir().unwrap();
        let (path, scan) = folder_with_two_maps(dir.path());
        // Recent holds Isle by the path it was opened with, not the scan's canonical one.
        let recent = [
            path.join("Isle.ssmap"),
            PathBuf::from("/elsewhere/Far.ssmap"),
        ];
        let known = known_entries(&recent, &[], |_| Info::default());
        let folders = [folder_entries(&path, Some(&scan), &[], |_| Info::default())];
        let all = all_entries(&known, &folders);
        let lists = Lists {
            recent: &known,
            all: &all,
            open: &[],
            folders: &folders,
        };
        let listed = select(View::All, &lists, "", Sort::Name);
        assert_eq!(names(&listed), ["Coast", "Far", "Isle"]);
        assert_eq!(lists.counts().all, 3);
        assert_eq!(lists.counts().recent, 2);
        // The same folder added twice still lists each Map once.
        let twice = [folders[0].clone(), folders[0].clone()];
        assert_eq!(all_entries(&known, &twice).len(), 3);
    }

    #[test]
    fn a_folders_map_open_in_a_tab_is_marked_with_its_tab() {
        let dir = tempfile::tempdir().unwrap();
        let (path, scan) = folder_with_two_maps(dir.path());
        let tabs = [OpenTab {
            path: Some(path.join("Isle.ssmap")),
            name: "Isle.ssmap".into(),
            canvas: (64, 64),
            blank: false,
        }];
        let folder = folder_entries(&path, Some(&scan), &tabs, |_| Info::default());
        let maps = folder.maps.unwrap();
        let isle = maps.iter().find(|entry| entry.name == "Isle").unwrap();
        assert_eq!(isle.tab, Some(0));
        let coast = maps.iter().find(|entry| entry.name == "Coast").unwrap();
        assert_eq!(coast.tab, None);
    }
}
