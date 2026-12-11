//! The modal progress dialog of a PNG export, and the toast that says how it ended. The
//! export itself, an `ExportRun` from `starscript-render`, needs no window; the app steps it
//! once per egui frame and shows its status here.

use std::path::Path;
use std::time::Duration;

use eframe::egui;
use starscript_core::{ExportSize, credits_file_path};
use starscript_render::ExportStatus;

use crate::editor::Editor;
use crate::{dialog, theme};

/// How an export ended, for the toast that says so.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Ended {
    Canceled,
    /// The PNG is in place at the run's destination. The number is how many Assets the
    /// credits file written beside it credits; `None` when no credits file was written.
    Finished(ExportSize, Option<usize>),
    Failed(String),
}

/// Tells the user, on `editor`'s toasts, how the export to `dest` ended. A finished export's
/// toast can show the PNG in the system file manager; the credits file sits beside it, and
/// the toast names it when one was written.
pub(crate) fn report(editor: &mut Editor, ended: Ended, dest: &Path) {
    match ended {
        Ended::Canceled => editor.info("Export canceled"),
        Ended::Finished(size, credited) => {
            let mut text = format!(
                "Exported {} × {} px to {}",
                size.width,
                size.height,
                dest.display()
            );
            if let Some(assets) = credited {
                let file = credits_file_path(dest);
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let noun = if assets == 1 { "Asset" } else { "Assets" };
                text.push_str(&format!(". Saved credits for {assets} {noun} in {name}."));
            }
            editor.info_with_reveal(text, dest.to_path_buf());
        }
        Ended::Failed(message) => editor.error(format!("Export failed: {message}")),
    }
}

/// "12 s left", "2 min 5 s left".
pub fn time_left_text(left: Duration) -> String {
    let seconds = left.as_secs_f64().ceil() as u64;
    if seconds < 60 {
        format!("{seconds} s left")
    } else {
        format!("{} min {} s left", seconds / 60, seconds % 60)
    }
}

/// The modal progress dialog. Returns true when Cancel is pressed (or Esc).
pub fn show_progress(
    ctx: &egui::Context,
    dest: &Path,
    status: ExportStatus,
    time_left: Option<Duration>,
) -> bool {
    let mut cancel = false;
    let shown = dialog::show(ctx, "export_progress", "Exporting PNG", 380.0, |ui| {
        let p = theme::palette(ui.ctx());
        ui.label(egui::RichText::new(dest.display().to_string()).color(p.text_secondary));
        ui.add_space(8.0);
        match status {
            ExportStatus::WaitingForDerivedData => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Waiting for rebuild");
                });
            }
            ExportStatus::Rendering { done, total } => {
                let fraction = if total == 0 {
                    0.0
                } else {
                    done as f32 / total as f32
                };
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .fill(p.gold)
                        .text(format!("{done} of {total} tiles")),
                );
                if let Some(left) = time_left {
                    ui.label(egui::RichText::new(time_left_text(left)).color(p.text_secondary));
                }
            }
        }
        dialog::buttons(ui, |ui| {
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });
    cancel || shown.canceled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toast::ToastAction;

    fn size() -> ExportSize {
        ExportSize {
            width: 10,
            height: 10,
            dpi: None,
            warn_large: false,
        }
    }

    fn editor() -> Editor {
        use starscript_core::{Canvas, DistanceUnit, Map, Scale};
        Editor::new(Map::new(Canvas::new(
            100,
            100,
            Scale::new(1.0, DistanceUnit::Miles),
        )))
    }

    #[test]
    fn a_finished_export_offers_to_show_the_png() {
        let mut editor = editor();
        let dest = Path::new("/maps/Isle.png");
        report(&mut editor, Ended::Finished(size(), None), dest);
        let toast = editor.notice().expect("a toast").clone();
        assert_eq!(toast.text, "Exported 10 × 10 px to /maps/Isle.png");
        assert_eq!(toast.action, Some(ToastAction::Reveal(dest.to_path_buf())));
        let mut revealed = None;
        editor.run_toast_action_with(toast.action.expect("an action"), |path| {
            revealed = Some(path.to_path_buf());
            Ok(())
        });
        assert_eq!(revealed.as_deref(), Some(dest));
    }

    #[test]
    fn a_finished_export_names_the_credits_file_it_wrote() {
        let mut editor = editor();
        let dest = Path::new("/maps/Isle.png");
        report(&mut editor, Ended::Finished(size(), Some(2)), dest);
        let toast = editor.notice().expect("a toast");
        assert_eq!(
            toast.text,
            "Exported 10 × 10 px to /maps/Isle.png. Saved credits for 2 Assets in Isle.credits.txt."
        );
        assert_eq!(toast.action, Some(ToastAction::Reveal(dest.to_path_buf())));

        report(&mut editor, Ended::Finished(size(), Some(1)), dest);
        let toast = editor.notice().expect("a toast");
        assert!(
            toast
                .text
                .ends_with("Saved credits for 1 Asset in Isle.credits.txt.")
        );
    }

    #[test]
    fn a_reveal_that_fails_says_so() {
        let mut editor = editor();
        let dest = Path::new("/maps/Isle.png");
        report(&mut editor, Ended::Finished(size(), None), dest);
        let action = editor
            .notice()
            .and_then(|t| t.action.clone())
            .expect("an action");
        editor.run_toast_action_with(action, |_| Err("no file manager".to_owned()));
        let toast = editor.notice().expect("a toast");
        assert!(toast.is_error());
        assert_eq!(toast.text, "Couldn’t show the file: no file manager");
    }

    #[test]
    fn a_failed_or_canceled_export_offers_no_reveal() {
        for ended in [Ended::Canceled, Ended::Failed("disk full".to_owned())] {
            let mut editor = editor();
            report(&mut editor, ended, Path::new("/maps/Isle.png"));
            assert_eq!(editor.notice().expect("a toast").action, None);
        }
    }
}
