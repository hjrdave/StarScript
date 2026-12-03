//! The Keyboard Shortcuts window, opened from the Help menu. Its tool and menu rows are built
//! from `ToolId::ALL` and the menu items, so they follow the keys the input code uses.

use eframe::egui;

use crate::menu::{self, Command};
use crate::theme;
use crate::tools::{self, ToolId};

/// Whether to show ⌘ in shortcut labels rather than Ctrl.
const MAC: bool = cfg!(target_os = "macos");

/// One titled group of shortcuts, as (keys, what they do).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Group {
    pub title: String,
    pub rows: Vec<(String, String)>,
}

/// Every shortcut, grouped: Tools, then one group per menu with shortcuts, then the keys that
/// work while drawing.
pub(crate) fn groups() -> Vec<Group> {
    let mut groups = vec![Group {
        title: "Tools".into(),
        rows: ToolId::ALL
            .iter()
            .filter(|tool| tool.shortcut().is_some())
            .map(|tool| (tool.shortcut_text(), tool.label().to_owned()))
            .collect(),
    }];
    let everything = menu::State {
        has_map: true,
        tabs: vec![menu::TabState::default(); 9],
        ..menu::State::default()
    };
    for menu in menu::menus(&everything) {
        let mut rows: Vec<(String, String)> = Vec::new();
        for item in menu.items() {
            let Some(shortcut) = item.shortcut else {
                continue;
            };
            if matches!(item.command, Command::ShowTab(_)) {
                continue;
            }
            let keys = shortcut.label(MAC);
            // Delete and Delete nodes share a key: list it once.
            if rows.iter().all(|(k, _)| *k != keys) {
                rows.push((keys, item.title.trim_end_matches('…').to_owned()));
            }
        }
        if !rows.is_empty() {
            groups.push(Group {
                title: menu.title.to_owned(),
                rows,
            });
        }
    }
    groups.push(Group {
        title: "While drawing".into(),
        rows: tools::drawing_keys()
            .into_iter()
            .map(|(keys, what)| (keys, what.to_owned()))
            .collect(),
    });
    groups
}

/// The window's state.
#[derive(Default)]
pub(crate) struct Shortcuts {
    pub open: bool,
}

impl Shortcuts {
    /// Shows the window when it is open.
    pub(crate) fn show(&mut self, ctx: &egui::Context) {
        egui::Window::new("Keyboard Shortcuts")
            .open(&mut self.open)
            .default_width(420.0)
            .vscroll(true)
            .show(ctx, |ui| {
                let palette = theme::palette(ui.ctx());
                for group in groups() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(&group.title)
                            .color(palette.text_primary)
                            .strong(),
                    );
                    egui::Grid::new(("shortcuts", &group.title))
                        .num_columns(2)
                        .spacing([16.0, 4.0])
                        .show(ui, |ui| {
                            for (keys, what) in &group.rows {
                                ui.label(egui::RichText::new(keys).monospace());
                                ui.label(what);
                                ui.end_row();
                            }
                        });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_every_tool_and_menu_shortcut_and_the_drawing_keys() {
        let groups = groups();
        let titles: Vec<_> = groups.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles.first(), Some(&"Tools"));
        assert!(titles.contains(&"Edit"));
        assert!(titles.contains(&"View"));
        assert_eq!(titles.last(), Some(&"While drawing"));
        let tools = &groups[0];
        for tool in ToolId::ALL.iter().filter(|t| t.shortcut().is_some()) {
            assert!(
                tools
                    .rows
                    .contains(&(tool.shortcut_text(), tool.label().to_owned())),
                "{tool:?}"
            );
        }
        let edit = groups.iter().find(|g| g.title == "Edit").unwrap();
        let undo = menu::shortcut(Command::Undo).unwrap().label(MAC);
        assert!(edit.rows.iter().any(|(keys, _)| *keys == undo));
        let drawing = groups.last().unwrap();
        assert!(drawing.rows.iter().any(|(keys, _)| keys == "L"));
        assert!(drawing.rows.iter().any(|(keys, _)| keys == "Shift+arrows"));
        // The window lists its own key.
        let help = groups.iter().find(|g| g.title == "Help").unwrap();
        let key = menu::shortcut(Command::KeyboardShortcuts)
            .unwrap()
            .label(MAC);
        assert!(help.rows.iter().any(|(keys, _)| *keys == key));
        // Lock and Hide Selection (issue 899) are in the Object group.
        let object = groups.iter().find(|g| g.title == "Object").unwrap();
        for command in [Command::LockSelection, Command::HideSelection] {
            let key = menu::shortcut(command).unwrap().label(MAC);
            assert!(
                object.rows.iter().any(|(keys, _)| *keys == key),
                "{command:?}"
            );
        }
    }
}
