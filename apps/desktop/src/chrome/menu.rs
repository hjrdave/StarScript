//! The menu bar as data: every item with its title, shortcut and whether it is enabled.
//!
//! No egui types here. The egui menu bar draws [`menus`], and the native macOS menu is built
//! from the same list, so the two cannot drift apart. [`shortcut`] is also what the keyboard
//! handler reads, so the label on an item is the key that runs it.

use crate::{file_actions, tab_strip};

/// Everything a menu item can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    NewMap,
    NewTab,
    Open,
    CloseTab,
    /// Reopens the saved Map closed most recently.
    ReopenClosedTab,
    Save,
    SaveAs,
    SaveAsTemplate,
    /// Throws away the unsaved changes and reopens the Map file, after asking.
    RevertToSaved,
    /// Shows the active Map's file in the system file manager.
    RevealFile,
    ExportPng,
    ReExport,
    Undo,
    Redo,
    Delete,
    Copy,
    Cut,
    Paste,
    Duplicate,
    SelectAll,
    /// Selects the active Group's Objects that are not selected, and deselects the rest.
    SelectInverse,
    /// Selects every Stamp of the selected Stamps' Assets and their Variant groups.
    SelectSameAsset,
    Deselect,
    DeleteNodes,
    FinishNodeEdit,
    CancelGesture,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomSelection,
    /// Frames the selected board (the Canvas or an Artboard).
    ZoomBoard,
    /// Frames every board.
    ZoomAll,
    ActualSize,
    ToggleLayers,
    ToggleProperties,
    /// Shows the Map section in the left sidebar.
    ShowMap,
    /// Shows the Artboards section in the left sidebar.
    ShowBoards,
    /// Shows the Assets section in the left sidebar.
    ShowAssets,
    /// Shows the History section in the left sidebar.
    ShowHistory,
    HidePanels,
    Home,
    /// ⌘`n` for `n` in 2 to 9.
    Tab(u8),
    LabelStyles,
    /// Adds an Artboard the size of the Canvas, beside the other boards.
    NewArtBoard,
    /// Opens the Landmass Wizard section in the left sidebar (#1166).
    LandmassWizard,
    EmbedAssets,
    UpdateFromPacks,
    NewGroup,
    Group,
    Ungroup,
    DeleteGroup,
    Union,
    Subtract,
    SplitApart,
    ShuffleVariant,
    /// Locks the selection, or unlocks it if it is all locked.
    LockSelection,
    /// Hides the selected Groups, or shows them if they are all hidden.
    HideSelection,
    BringForward,
    SendBackward,
    BringToFront,
    SendToBack,
    /// Lines the selected Objects up, or a lone one on its board.
    Align(crate::editor::Alignment),
    /// Spreads three or more selected Objects out with equal gaps.
    Distribute(crate::editor::Distribute),
    /// The Window menu's entry for the Map in this tab.
    ShowTab(usize),
    Credits,
    KeyboardShortcuts,
    CheckForUpdates,
    ToggleUpdateCheck,
}

/// The keys the menu uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    A,
    C,
    E,
    G,
    H,
    I,
    J,
    L,
    N,
    O,
    S,
    T,
    V,
    W,
    X,
    Z,
    Plus,
    Minus,
    /// The `[` key.
    BracketLeft,
    /// The `]` key.
    BracketRight,
    /// The digit key `0` to `9`.
    Num(u8),
    Tab,
    Enter,
    Escape,
    Backspace,
    Slash,
}

/// A key and its modifiers. `command` is ⌘ on macOS and Ctrl elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub command: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Shortcut {
    const fn new(command: bool, shift: bool, alt: bool, key: Key) -> Self {
        Self {
            command,
            shift,
            alt,
            key,
        }
    }

    /// The label shown beside the item: `⇧⌘Z` on macOS, `Ctrl+Shift+Z` elsewhere.
    pub fn label(self, mac: bool) -> String {
        let key = match (self.key, mac) {
            (Key::A, _) => "A".to_owned(),
            (Key::C, _) => "C".to_owned(),
            (Key::V, _) => "V".to_owned(),
            (Key::X, _) => "X".to_owned(),
            (Key::E, _) => "E".to_owned(),
            (Key::G, _) => "G".to_owned(),
            (Key::I, _) => "I".to_owned(),
            (Key::J, _) => "J".to_owned(),
            (Key::N, _) => "N".to_owned(),
            (Key::O, _) => "O".to_owned(),
            (Key::S, _) => "S".to_owned(),
            (Key::T, _) => "T".to_owned(),
            (Key::W, _) => "W".to_owned(),
            (Key::H, _) => "H".to_owned(),
            (Key::L, _) => "L".to_owned(),
            (Key::Z, _) => "Z".to_owned(),
            (Key::Plus, _) => "+".to_owned(),
            (Key::Minus, true) => "−".to_owned(),
            (Key::Minus, false) => "-".to_owned(),
            (Key::BracketLeft, _) => "[".to_owned(),
            (Key::BracketRight, _) => "]".to_owned(),
            (Key::Num(n), _) => n.to_string(),
            (Key::Tab, true) => "⇥".to_owned(),
            (Key::Tab, false) => "Tab".to_owned(),
            (Key::Enter, true) => "⏎".to_owned(),
            (Key::Enter, false) => "Enter".to_owned(),
            (Key::Escape, _) => "Esc".to_owned(),
            (Key::Backspace, true) => "⌫".to_owned(),
            (Key::Backspace, false) => "Backspace".to_owned(),
            (Key::Slash, _) => "/".to_owned(),
        };
        if mac {
            // Apple's order: ⌥ ⇧ ⌘.
            let alt = if self.alt { "⌥" } else { "" };
            let shift = if self.shift { "⇧" } else { "" };
            let command = if self.command { "⌘" } else { "" };
            format!("{alt}{shift}{command}{key}")
        } else {
            let mut parts = Vec::new();
            if self.command {
                parts.push("Ctrl");
            }
            if self.alt {
                parts.push("Alt");
            }
            if self.shift {
                parts.push("Shift");
            }
            parts.push(&key);
            parts.join("+")
        }
    }
}

/// The key that runs `command`, if it has one.
pub fn shortcut(command: Command) -> Option<Shortcut> {
    use Command::*;
    let (c, s, a) = (true, true, true);
    Some(match command {
        NewMap => Shortcut::new(c, !s, !a, Key::N),
        NewTab => Shortcut::new(c, !s, !a, Key::T),
        ReopenClosedTab => Shortcut::new(c, s, !a, Key::T),
        Open => Shortcut::new(c, !s, !a, Key::O),
        CloseTab => Shortcut::new(c, !s, !a, Key::W),
        Save => Shortcut::new(c, !s, !a, Key::S),
        SaveAs => Shortcut::new(c, s, !a, Key::S),
        ExportPng => Shortcut::new(c, !s, !a, Key::E),
        Undo => Shortcut::new(c, !s, !a, Key::Z),
        Redo => Shortcut::new(c, s, !a, Key::Z),
        Delete | DeleteNodes => Shortcut::new(!c, !s, !a, Key::Backspace),
        Copy => Shortcut::new(c, !s, !a, Key::C),
        Cut => Shortcut::new(c, !s, !a, Key::X),
        Paste => Shortcut::new(c, !s, !a, Key::V),
        Duplicate => Shortcut::new(c, !s, !a, Key::J),
        SelectAll => Shortcut::new(c, !s, !a, Key::A),
        Deselect => Shortcut::new(c, s, !a, Key::A),
        SelectInverse => Shortcut::new(c, s, !a, Key::I),
        FinishNodeEdit => Shortcut::new(!c, !s, !a, Key::Enter),
        CancelGesture => Shortcut::new(!c, !s, !a, Key::Escape),
        ZoomIn => Shortcut::new(c, !s, !a, Key::Plus),
        ZoomOut => Shortcut::new(c, !s, !a, Key::Minus),
        ZoomFit => Shortcut::new(!c, s, !a, Key::Num(1)),
        ZoomSelection => Shortcut::new(!c, s, !a, Key::Num(2)),
        ActualSize => Shortcut::new(!c, s, !a, Key::Num(0)),
        ToggleLayers => Shortcut::new(c, !s, a, Key::Num(1)),
        ToggleProperties => Shortcut::new(c, !s, a, Key::Num(2)),
        ShowMap => Shortcut::new(c, !s, a, Key::Num(6)),
        ShowBoards => Shortcut::new(c, !s, a, Key::Num(3)),
        ShowAssets => Shortcut::new(c, !s, a, Key::Num(4)),
        ShowHistory => Shortcut::new(c, !s, a, Key::Num(5)),
        HidePanels => Shortcut::new(!c, !s, !a, Key::Tab),
        Home => Shortcut::new(c, !s, !a, Key::Num(1)),
        Tab(n @ 2..=9) => Shortcut::new(c, !s, !a, Key::Num(n)),
        NewGroup => Shortcut::new(c, s, !a, Key::N),
        Group => Shortcut::new(c, !s, !a, Key::G),
        Ungroup => Shortcut::new(c, s, !a, Key::G),
        LockSelection => Shortcut::new(c, s, !a, Key::L),
        HideSelection => Shortcut::new(c, s, !a, Key::H),
        BringForward => Shortcut::new(c, !s, !a, Key::BracketRight),
        SendBackward => Shortcut::new(c, !s, !a, Key::BracketLeft),
        BringToFront => Shortcut::new(c, s, !a, Key::BracketRight),
        SendToBack => Shortcut::new(c, s, !a, Key::BracketLeft),
        KeyboardShortcuts => Shortcut::new(c, !s, !a, Key::Slash),
        _ => return None,
    })
}

/// One tab in the Window menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabState {
    pub name: String,
    pub active: bool,
}

/// What the menus depend on: the active tab's state, read afresh every frame.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// A Map is showing (not Home).
    pub has_map: bool,
    pub node_edit: bool,
    pub nodes_selected: bool,
    pub gesture_open: bool,
    pub undo_label: Option<String>,
    pub can_undo: bool,
    pub redo_label: Option<String>,
    pub can_redo: bool,
    pub has_selection: bool,
    /// A board is selected with the Artboard tool.
    pub board_selected: bool,
    /// The Map has Artboards besides the Canvas.
    pub multiple_boards: bool,
    /// Copy or Cut has taken something Paste can put back.
    pub can_paste: bool,
    /// The active Group has Objects to select.
    pub can_select_all: bool,
    /// The Selection holds a Stamp, so Select Same Asset has something to match.
    pub can_select_same_asset: bool,
    pub has_active_group: bool,
    pub can_combine: bool,
    pub can_split: bool,
    pub can_shuffle: bool,
    /// Bring Forward, Send Backward, Bring to Front and Send to Back would each change the
    /// Stacking order.
    pub can_arrange: [bool; 4],
    /// What Lock Selection does: `Some(true)` unlocks (all are locked), `Some(false)` locks,
    /// `None` when there is nothing it can lock.
    pub lock_selection: Option<bool>,
    /// The same for Hide Selection, which takes Groups only.
    pub hide_selection: Option<bool>,
    pub can_align: bool,
    pub can_distribute: bool,
    pub can_re_export: bool,
    /// The Map has a file and unsaved changes, so Revert to Saved has something to undo.
    pub can_revert: bool,
    /// Reopen Closed Tab has a saved Map to reopen.
    pub can_reopen_tab: bool,
    /// The active Map has a file, so it can be shown in the file manager.
    pub has_file: bool,
    /// Open Maps, in tab order.
    pub tabs: Vec<TabState>,
    pub updates_at_startup: bool,
    pub checking_for_updates: bool,
}

/// One entry of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Item(Item),
    Separator,
    /// The Open Recent submenu, whose entries come from the recent files list.
    OpenRecent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub command: Command,
    pub title: String,
    pub shortcut: Option<Shortcut>,
    pub enabled: bool,
    /// `Some` for an item with a checkmark: whether it is ticked.
    pub checked: Option<bool>,
    /// Why the item is disabled, shown on hover where the menu can show it (not the native
    /// macOS menu).
    pub disabled_hint: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

impl Menu {
    /// The items, without separators.
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.entries.iter().filter_map(|entry| match entry {
            Entry::Item(item) => Some(item),
            _ => None,
        })
    }

    pub fn item(&self, command: Command) -> Option<&Item> {
        self.items().find(|item| item.command == command)
    }
}

fn menu_item(command: Command, title: impl Into<String>, enabled: bool) -> Item {
    Item {
        command,
        title: title.into(),
        shortcut: shortcut(command),
        enabled,
        checked: None,
        disabled_hint: None,
    }
}

fn item(command: Command, title: impl Into<String>, enabled: bool) -> Entry {
    Entry::Item(menu_item(command, title, enabled))
}

fn checked(command: Command, title: impl Into<String>, enabled: bool, on: bool) -> Entry {
    Entry::Item(Item {
        checked: Some(on),
        ..menu_item(command, title, enabled)
    })
}

/// "Undo" or "Undo Add Group".
fn with_label(verb: &str, label: Option<&str>) -> String {
    match label {
        Some(label) if !label.is_empty() => format!("{verb} {label}"),
        _ => verb.to_owned(),
    }
}

/// The Object menu's entries: combining, Variants, the Stacking order, then aligning and
/// distributing (issue 772).
fn object_entries(state: &State) -> Vec<Entry> {
    use Command::*;
    let map = state.has_map;
    vec![
        item(Union, "Union", map && state.can_combine),
        item(Subtract, "Subtract", map && state.can_combine),
        item(SplitApart, "Split Apart", map && state.can_split),
        item(ShuffleVariant, "Shuffle Variant", map && state.can_shuffle),
        Entry::Separator,
        item(
            LockSelection,
            match state.lock_selection {
                Some(true) => "Unlock Selection",
                _ => "Lock Selection",
            },
            map && state.lock_selection.is_some(),
        ),
        item(
            HideSelection,
            match state.hide_selection {
                Some(true) => "Show Selected Groups",
                _ => "Hide Selected Groups",
            },
            map && state.hide_selection.is_some(),
        ),
        Entry::Separator,
        item(BringForward, "Bring Forward", map && state.can_arrange[0]),
        item(SendBackward, "Send Backward", map && state.can_arrange[1]),
        item(BringToFront, "Bring to Front", map && state.can_arrange[2]),
        item(SendToBack, "Send to Back", map && state.can_arrange[3]),
        Entry::Separator,
    ]
    .into_iter()
    .chain(
        crate::editor::Alignment::ALL
            .map(|align| item(Align(align), align.label(), map && state.can_align)),
    )
    .chain([Entry::Separator])
    .chain(crate::editor::Distribute::ALL.map(|distribute| {
        item(
            Distribute(distribute),
            distribute.label(),
            map && state.can_distribute,
        )
    }))
    .collect()
}

/// The File menu's entries.
fn file_entries(state: &State) -> Vec<Entry> {
    use Command::*;
    use Entry::Separator;
    let map = state.has_map;
    vec![
        item(NewMap, "New Map…", true),
        item(NewTab, "New Tab", true),
        item(Open, "Open…", true),
        Entry::OpenRecent,
        Separator,
        item(CloseTab, "Close Tab", map),
        item(ReopenClosedTab, "Reopen Closed Tab", state.can_reopen_tab),
        item(Save, "Save", map),
        item(SaveAs, "Save As…", map),
        item(RevertToSaved, "Revert to Saved", map && state.can_revert),
        item(SaveAsTemplate, "Save as Template…", map),
        Entry::Item(Item {
            disabled_hint: (map && !state.has_file).then_some(SAVE_FIRST),
            ..menu_item(
                RevealFile,
                file_actions::REVEAL_LABEL,
                map && state.has_file,
            )
        }),
        Separator,
        item(ExportPng, "Export PNG…", map),
        item(ReExport, "Re-export", map && state.can_re_export),
    ]
}

/// Why Show in Finder is disabled for a Map with no file.
pub(crate) const SAVE_FIRST: &str = "Save the Map first";

/// Every menu, in order, for the given state.
pub fn menus(state: &State) -> Vec<Menu> {
    use Command::*;
    use Entry::Separator;
    let map = state.has_map;
    let file = file_entries(state);
    // Delete and Duplicate act on the Selection, or on the board the Artboard tool selected.
    let acts = map && (state.has_selection || state.board_selected);
    let mut edit = vec![
        item(
            Undo,
            with_label("Undo", state.undo_label.as_deref()),
            map && state.can_undo,
        ),
        item(
            Redo,
            with_label("Redo", state.redo_label.as_deref()),
            map && state.can_redo,
        ),
        Separator,
        item(Cut, "Cut", map && state.has_selection),
        item(Copy, "Copy", map && state.has_selection),
        item(Paste, "Paste", map && state.can_paste),
        item(Duplicate, "Duplicate", acts),
        item(Delete, "Delete", acts),
        item(SelectAll, "Select All", map && state.can_select_all),
        item(SelectInverse, "Select Inverse", map && state.can_select_all),
        item(
            SelectSameAsset,
            "Select Same Asset",
            map && state.can_select_same_asset,
        ),
        item(Deselect, "Deselect", map && state.has_selection),
    ];
    if map && state.node_edit {
        edit.extend([
            Separator,
            item(DeleteNodes, "Delete Points", state.nodes_selected),
            item(FinishNodeEdit, "Finish Point Editing", true),
            item(CancelGesture, "Cancel Gesture", state.gesture_open),
        ]);
    }
    let mut view = vec![
        item(ZoomIn, "Zoom In", map),
        item(ZoomOut, "Zoom Out", map),
        item(ZoomFit, "Zoom to Fit", map),
        item(
            ZoomSelection,
            "Zoom to Selection",
            map && state.has_selection,
        ),
        item(ZoomBoard, "Zoom to Artboard", map && state.board_selected),
        item(ZoomAll, "Zoom to All Boards", map && state.multiple_boards),
        item(ActualSize, "Actual Size", map),
        Separator,
        item(ToggleLayers, "Toggle Layers", map),
        item(ToggleProperties, "Toggle Properties", map),
        item(ShowMap, "Map", map),
        item(ShowBoards, "Artboards", map && state.multiple_boards),
        item(ShowAssets, "Assets", map),
        item(ShowHistory, "History", map),
        item(HidePanels, "Hide Panels", map),
        Separator,
        item(Home, "Home", true),
    ];
    for n in 2..=9u8 {
        let exists = tab_strip::slot_for_number(n, state.tabs.len()).is_some();
        view.push(item(Tab(n), format!("Tab {n}"), exists));
    }
    let window: Vec<Entry> = state
        .tabs
        .iter()
        .enumerate()
        .map(|(index, tab)| checked(ShowTab(index), tab.name.clone(), true, tab.active))
        .collect();
    vec![
        Menu {
            title: "File",
            entries: file,
        },
        Menu {
            title: "Edit",
            entries: edit,
        },
        Menu {
            title: "View",
            entries: view,
        },
        Menu {
            title: "Map",
            entries: vec![
                item(LabelStyles, "Label Styles…", map),
                Separator,
                item(NewArtBoard, "New Artboard", map),
                Separator,
                item(LandmassWizard, "Landmass Wizard…", map),
                Separator,
                item(EmbedAssets, "Embed Assets", map),
                item(UpdateFromPacks, "Update from Packs", map),
            ],
        },
        Menu {
            title: "Layer",
            entries: vec![
                item(NewGroup, "New Group", map),
                Separator,
                item(Group, "Group", map && state.has_selection),
                item(Ungroup, "Ungroup", map && state.has_selection),
                Separator,
                item(DeleteGroup, "Delete Group", map && state.has_active_group),
            ],
        },
        Menu {
            title: "Object",
            entries: object_entries(state),
        },
        Menu {
            title: "Window",
            entries: window,
        },
        Menu {
            title: "Help",
            entries: vec![
                item(KeyboardShortcuts, "Keyboard Shortcuts…", true),
                item(Credits, "Credits…", true),
                Separator,
                item(
                    CheckForUpdates,
                    "Check for Updates Now",
                    !state.checking_for_updates,
                ),
                checked(
                    ToggleUpdateCheck,
                    "Check for updates at startup",
                    true,
                    state.updates_at_startup,
                ),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> State {
        State {
            has_map: true,
            tabs: vec![TabState {
                name: "a.ssmap".into(),
                active: true,
            }],
            ..State::default()
        }
    }

    fn find(menus: &[Menu], title: &str, command: Command) -> Item {
        menus
            .iter()
            .find(|menu| menu.title == title)
            .and_then(|menu| menu.item(command))
            .unwrap_or_else(|| panic!("{title} has {command:?}"))
            .clone()
    }

    #[test]
    fn on_home_only_the_map_free_items_are_enabled() {
        let menus = menus(&State::default());
        for (title, command) in [
            ("File", Command::NewMap),
            ("File", Command::Open),
            ("View", Command::Home),
            ("Help", Command::Credits),
        ] {
            assert!(find(&menus, title, command).enabled, "{command:?}");
        }
        for (title, command) in [
            ("File", Command::Save),
            ("File", Command::ExportPng),
            ("Map", Command::EmbedAssets),
            ("Map", Command::UpdateFromPacks),
            ("Layer", Command::NewGroup),
            ("View", Command::ZoomIn),
        ] {
            assert!(!find(&menus, title, command).enabled, "{command:?}");
        }
    }

    #[test]
    fn reopen_closed_tab_needs_a_closed_map_even_on_home() {
        let item = |can_reopen_tab| {
            let state = State {
                can_reopen_tab,
                ..State::default()
            };
            find(&menus(&state), "File", Command::ReopenClosedTab)
        };
        assert!(!item(false).enabled);
        assert!(item(true).enabled);
        assert_ne!(
            shortcut(Command::ReopenClosedTab),
            shortcut(Command::NewTab)
        );
    }

    /// Every Object is a Layer now (ADR 0018), so the Layer menu's Delete names what it
    /// deletes: the active Group.
    #[test]
    fn the_layer_menu_says_it_deletes_the_group() {
        let m = menus(&State {
            has_active_group: true,
            ..open()
        });
        assert_eq!(
            find(&m, "Layer", Command::DeleteGroup).title,
            "Delete Group"
        );
    }

    #[test]
    fn edit_and_object_items_follow_the_state() {
        let menus_for = |state: &State| menus(state);
        let m = menus_for(&open());
        for (title, command) in [
            ("Edit", Command::Undo),
            ("Edit", Command::Redo),
            ("Edit", Command::Delete),
            ("Edit", Command::SelectAll),
            ("Edit", Command::SelectInverse),
            ("Edit", Command::SelectSameAsset),
            ("Edit", Command::Deselect),
            ("View", Command::ZoomSelection),
            ("Layer", Command::DeleteGroup),
            ("Layer", Command::Group),
            ("Layer", Command::Ungroup),
            ("File", Command::ReExport),
            ("Object", Command::Union),
            ("Object", Command::Subtract),
            ("Object", Command::SplitApart),
            ("Object", Command::ShuffleVariant),
            ("Object", Command::BringForward),
            ("Object", Command::SendBackward),
            ("Object", Command::BringToFront),
            ("Object", Command::SendToBack),
        ] {
            assert!(!find(&m, title, command).enabled, "{command:?}");
        }
        let m = menus_for(&State {
            has_selection: true,
            can_paste: true,
            can_select_all: true,
            can_select_same_asset: true,
            has_active_group: true,
            can_combine: true,
            can_split: true,
            can_shuffle: true,
            can_arrange: [true; 4],
            can_re_export: true,
            ..open()
        });
        for (title, command) in [
            ("Edit", Command::Delete),
            ("Edit", Command::SelectAll),
            ("Edit", Command::SelectInverse),
            ("Edit", Command::SelectSameAsset),
            ("Edit", Command::Deselect),
            ("View", Command::ZoomSelection),
            ("Layer", Command::DeleteGroup),
            ("Layer", Command::Group),
            ("Layer", Command::Ungroup),
            ("File", Command::ReExport),
            ("Object", Command::Union),
            ("Object", Command::Subtract),
            ("Object", Command::SplitApart),
            ("Object", Command::ShuffleVariant),
            ("Object", Command::BringForward),
            ("Object", Command::SendBackward),
            ("Object", Command::BringToFront),
            ("Object", Command::SendToBack),
        ] {
            assert!(find(&m, title, command).enabled, "{command:?}");
        }
    }

    #[test]
    fn undo_and_redo_carry_the_command_names() {
        let m = menus(&State {
            can_undo: true,
            undo_label: Some("Add Layer".into()),
            can_redo: true,
            redo_label: Some("Move".into()),
            ..open()
        });
        assert_eq!(find(&m, "Edit", Command::Undo).title, "Undo Add Layer");
        assert_eq!(find(&m, "Edit", Command::Redo).title, "Redo Move");
        assert!(find(&m, "Edit", Command::Undo).enabled);
        let m = menus(&open());
        assert_eq!(find(&m, "Edit", Command::Undo).title, "Undo");
        assert_eq!(find(&m, "Edit", Command::Redo).title, "Redo");
    }

    #[test]
    fn node_edit_items_show_only_in_node_edit_mode() {
        let m = menus(&open());
        let edit = m.iter().find(|menu| menu.title == "Edit").unwrap();
        assert!(edit.item(Command::DeleteNodes).is_none());
        let m = menus(&State {
            node_edit: true,
            gesture_open: true,
            ..open()
        });
        assert!(!find(&m, "Edit", Command::DeleteNodes).enabled);
        assert!(find(&m, "Edit", Command::FinishNodeEdit).enabled);
        assert!(find(&m, "Edit", Command::CancelGesture).enabled);
    }

    #[test]
    fn map_menu_lists_label_styles_artboard_wizard_embed_and_update() {
        let m = menus(&open());
        let map = m.iter().find(|menu| menu.title == "Map").unwrap();
        let titles: Vec<_> = map.items().map(|item| item.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Label Styles…",
                "New Artboard",
                "Landmass Wizard…",
                "Embed Assets",
                "Update from Packs"
            ]
        );
        assert!(map.items().all(|item| item.enabled));
    }

    #[test]
    fn window_menu_ticks_the_active_tab() {
        let m = menus(&State {
            tabs: vec![
                TabState {
                    name: "a".into(),
                    active: false,
                },
                TabState {
                    name: "b".into(),
                    active: true,
                },
            ],
            ..open()
        });
        assert_eq!(find(&m, "Window", Command::ShowTab(0)).checked, Some(false));
        assert_eq!(find(&m, "Window", Command::ShowTab(1)).checked, Some(true));
        // Two Maps: Tab 2 and 3 exist, and 9 always reaches the last one.
        assert!(find(&m, "View", Command::Tab(3)).enabled);
        assert!(!find(&m, "View", Command::Tab(4)).enabled);
    }

    #[test]
    fn shortcut_labels_follow_the_platform() {
        let redo = shortcut(Command::Redo).unwrap();
        assert_eq!(redo.label(true), "⇧⌘Z");
        assert_eq!(redo.label(false), "Ctrl+Shift+Z");
        let panels = shortcut(Command::ToggleLayers).unwrap();
        assert_eq!(panels.label(true), "⌥⌘1");
        assert_eq!(panels.label(false), "Ctrl+Alt+1");
        assert_eq!(shortcut(Command::ZoomFit).unwrap().label(false), "Shift+1");
        assert_eq!(shortcut(Command::HidePanels).unwrap().label(true), "⇥");
    }

    #[test]
    fn no_two_commands_share_a_shortcut_except_the_delete_pair() {
        let mut seen: Vec<(Shortcut, Command)> = Vec::new();
        let commands = menus(&State {
            node_edit: true,
            has_map: true,
            ..State::default()
        })
        .into_iter()
        .flat_map(|menu| menu.entries)
        .filter_map(|entry| match entry {
            Entry::Item(item) => Some(item.command),
            _ => None,
        });
        for command in commands {
            let Some(key) = shortcut(command) else {
                continue;
            };
            if let Some((_, other)) = seen.iter().find(|(known, _)| *known == key) {
                assert!(
                    matches!((command, *other), (Command::DeleteNodes, Command::Delete)),
                    "{command:?} and {other:?} share {key:?}"
                );
            }
            seen.push((key, command));
        }
    }
}
