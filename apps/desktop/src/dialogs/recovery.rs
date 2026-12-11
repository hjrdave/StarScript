//! Writes the Recovery journal of the open Map (ADR 0005), and finds journals left by a
//! crash.
//!
//! Ops reach the journal within [`FLUSH_DELAY`] of being applied. A Map file's journal sits
//! beside it as `<map>.recovery`; a Map never saved journals under the platform data
//! directory instead, starting from a snapshot of the Map at its first flush.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use starscript_core::file::{Journal, JournalBase, JournalError, Recovered, recovery_path};
use starscript_core::{Map, Op};
use uuid::Uuid;

use crate::home::time_ago;
use starscript_session::SaveState;

/// How long applied Ops may wait before they are written: "within about a second".
const FLUSH_DELAY: Duration = Duration::from_millis(500);

/// The extension of journal files.
const EXTENSION: &str = "recovery";

pub struct Recovery {
    /// Where journals of Maps never saved go; `None` turns journaling them off.
    unsaved_dir: Option<PathBuf>,
    journal: Option<Journal>,
    /// The journal path to use for a Map never saved, once chosen.
    unsaved_path: Option<PathBuf>,
    /// Ops not yet written, and when the oldest of them was applied.
    pending: Vec<Op>,
    since: Option<Instant>,
    /// Writing failed; it is retried only after the next save, open or reset.
    failed: bool,
}

/// A journal left behind by a crash.
pub struct Found {
    pub path: PathBuf,
    pub recovered: Recovered,
    /// When the Map file the journal belongs to was last saved: `None` for a Map never
    /// saved, or if the file's time can't be read.
    pub saved: Option<SystemTime>,
    /// When the journal was last written, if its time can be read.
    pub autosaved: Option<SystemTime>,
}

impl Found {
    /// The line under the Recovery question saying how old the changes are, like "Last saved
    /// 2 days ago · changes autosaved 5 minutes ago". A time that can't be read is left out;
    /// `None` if neither can.
    pub fn times(&self, now: SystemTime) -> Option<String> {
        times_text(now, self.saved, self.autosaved)
    }
}

/// See [`Found::times`].
fn times_text(
    now: SystemTime,
    saved: Option<SystemTime>,
    autosaved: Option<SystemTime>,
) -> Option<String> {
    let saved = saved.map(|then| format!("Last saved {}", time_ago(now, then)));
    let autosaved = autosaved.map(|then| time_ago(now, then));
    match (saved, autosaved) {
        (Some(saved), Some(autosaved)) => Some(format!("{saved} · changes autosaved {autosaved}")),
        (Some(saved), None) => Some(saved),
        (None, Some(autosaved)) => Some(format!("Changes autosaved {autosaved}")),
        (None, None) => None,
    }
}

/// The modified time of the file at `path`, if it can be read.
fn modified(path: &Path) -> Option<SystemTime> {
    path.metadata().and_then(|meta| meta.modified()).ok()
}

impl Recovery {
    pub fn new(unsaved_dir: Option<PathBuf>) -> Self {
        Self {
            unsaved_dir,
            journal: None,
            unsaved_path: None,
            pending: Vec::new(),
            since: None,
            failed: false,
        }
    }

    /// The platform's directory for journals of Maps never saved.
    pub fn default_unsaved_dir() -> Option<PathBuf> {
        directories::ProjectDirs::from("", "", "StarScript")
            .map(|dirs| dirs.data_dir().join("Recovery"))
    }

    /// Queues Ops just applied to the Map.
    pub fn record(&mut self, ops: Vec<Op>, now: Instant) {
        if ops.is_empty() || self.failed {
            return;
        }
        self.since.get_or_insert(now);
        self.pending.extend(ops);
    }

    /// How long until queued Ops are due, or `None` if nothing is queued.
    pub fn due_in(&self, now: Instant) -> Option<Duration> {
        self.since
            .map(|since| FLUSH_DELAY.saturating_sub(now.duration_since(since)))
    }

    /// Whether Ops are queued but not yet written.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Writes queued Ops if they are due. `map` must already include them.
    pub fn flush_if_due(
        &mut self,
        now: Instant,
        document: &SaveState,
        map: &Map,
    ) -> Result<(), JournalError> {
        if self.due_in(now).is_some_and(|wait| wait.is_zero()) {
            self.flush(document, map)?;
        }
        Ok(())
    }

    /// Writes queued Ops now, starting the journal if this is the first write. A failure
    /// stops journaling until the next save, open or reset.
    pub fn flush(&mut self, document: &SaveState, map: &Map) -> Result<(), JournalError> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let ops = std::mem::take(&mut self.pending);
        self.since = None;
        let written = match &mut self.journal {
            Some(journal) => journal.append(&ops),
            None => self.start(document, map, &ops),
        };
        if written.is_err() {
            self.failed = true;
        }
        written
    }

    fn start(&mut self, document: &SaveState, map: &Map, ops: &[Op]) -> Result<(), JournalError> {
        let journal = match (document.path(), document.save_generation()) {
            (Some(path), Some(generation)) => {
                Journal::create(&recovery_path(path), &JournalBase::File { generation }, ops)?
            }
            _ => {
                // A Map never saved starts from what it is now, which already has `ops`.
                let Some(path) = self.unsaved_path() else {
                    return Ok(());
                };
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let base = JournalBase::Unsaved {
                    map: Box::new(map.view()),
                };
                Journal::create(&path, &base, &[])?
            }
        };
        self.journal = Some(journal);
        Ok(())
    }

    /// Starts a journal at once holding `ops`, replacing the one they were recovered from:
    /// after replaying a Map file's journal, or recovering a Map never saved (which starts
    /// from `map` as it is, ops and all).
    pub fn resume(
        &mut self,
        document: &SaveState,
        map: &Map,
        found: &Path,
        ops: &[Op],
    ) -> Result<(), JournalError> {
        let deleted = self.reset();
        if document.path().is_none() {
            self.unsaved_path = Some(found.to_path_buf());
        }
        let started = self.start(document, map, ops);
        self.failed = started.is_err();
        started.and(deleted.map_err(JournalError::from))
    }

    /// Forgets queued Ops and deletes the journal, as on Save, open, or discarding changes.
    /// Everything is forgotten even when the delete fails; the journal left behind is offered
    /// again on the next launch, so the caller should say so.
    pub fn reset(&mut self) -> std::io::Result<()> {
        self.pending.clear();
        self.since = None;
        self.failed = false;
        let deleted = match self.journal.take() {
            Some(journal) => journal.delete(),
            None => Ok(()),
        };
        self.unsaved_path = None;
        deleted
    }

    pub fn journal_path(&self) -> Option<&Path> {
        self.journal.as_ref().map(Journal::path)
    }

    fn unsaved_path(&mut self) -> Option<PathBuf> {
        let dir = self.unsaved_dir.as_ref()?;
        Some(
            self.unsaved_path
                .get_or_insert_with(|| dir.join(format!("{}.{EXTENSION}", Uuid::now_v7())))
                .clone(),
        )
    }

    /// The journal beside the Map file at `map_path`, if a crash left one. A journal in use
    /// by another window is not offered.
    pub fn find_beside(map_path: &Path) -> Result<Option<Found>, JournalError> {
        let path = recovery_path(map_path);
        match Recovered::read(&path) {
            Ok(Some(recovered)) => Ok(Some(Found {
                saved: modified(map_path),
                autosaved: modified(&path),
                path,
                recovered,
            })),
            Ok(None) | Err(JournalError::InUse) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Journals of Maps never saved that a crash left behind, newest first. Unreadable ones
    /// and those in use by another window are left alone.
    pub fn find_unsaved(&self) -> Vec<Found> {
        let Some(entries) = self
            .unsaved_dir
            .as_ref()
            .and_then(|dir| std::fs::read_dir(dir).ok())
        else {
            return Vec::new();
        };
        let mut found: Vec<Found> = entries
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == EXTENSION))
            .filter_map(|path| {
                let recovered = Recovered::read(&path).ok()??;
                if !matches!(recovered.base, JournalBase::Unsaved { .. }) {
                    return None;
                }
                let autosaved = modified(&path);
                Some(Found {
                    path,
                    recovered,
                    saved: None,
                    autosaved,
                })
            })
            .collect();
        // Unreadable times sort last.
        found.sort_by_key(|found| std::cmp::Reverse(found.autosaved));
        found
    }
}

/// A free path for a recovered copy of the Map file at `path`: `<name> (recovered).ssmap`,
/// numbered if that exists.
pub(crate) fn recovered_copy_path(path: &Path) -> PathBuf {
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let extension = starscript_session::EXTENSION;
    let mut n = 1;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let candidate = path.with_file_name(format!("{stem} (recovered{suffix}).{extension}"));
        if !candidate.exists() {
            return candidate;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_line_says_when_the_file_was_saved_and_the_changes_autosaved() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(100_000_000);
        let ago = |s| Some(now - Duration::from_secs(s));
        assert_eq!(
            times_text(now, ago(2 * 86_400), ago(5 * 60)).as_deref(),
            Some("Last saved 2 days ago · changes autosaved 5 minutes ago")
        );
        // A Map never saved has only the journal's time.
        assert_eq!(
            times_text(now, None, ago(10)).as_deref(),
            Some("Changes autosaved just now")
        );
        // A time that can't be read is left out.
        assert_eq!(
            times_text(now, ago(3600), None).as_deref(),
            Some("Last saved 1 hour ago")
        );
        assert_eq!(times_text(now, None, None), None);
    }

    #[test]
    fn a_journal_found_beside_a_map_file_has_both_file_times() {
        let dir = tempfile::tempdir().unwrap();
        let map_path = dir.path().join("Coast.ssmap");
        let canvas = starscript_core::Canvas::new(
            64,
            64,
            starscript_core::Scale::new(1.0, starscript_core::DistanceUnit::Miles),
        );
        starscript_core::file::MapFile::create(&map_path, &Map::new(canvas), None).unwrap();
        let base = JournalBase::File {
            generation: Uuid::nil(),
        };
        drop(Journal::create(&recovery_path(&map_path), &base, &[]).unwrap());
        let found = Recovery::find_beside(&map_path).unwrap().unwrap();
        assert_eq!(found.saved, modified(&map_path));
        assert_eq!(found.autosaved, modified(&found.path));
        assert!(found.saved.is_some() && found.autosaved.is_some());
        // No Map file to read a time from: only the journal's is given.
        std::fs::remove_file(&map_path).unwrap();
        let found = Recovery::find_beside(&map_path).unwrap().unwrap();
        assert_eq!(found.saved, None);
        assert!(found.autosaved.is_some());
    }

    #[test]
    fn recovered_copies_take_the_first_free_name() {
        let dir = tempfile::tempdir().unwrap();
        let map = dir.path().join("Coast.ssmap");
        let first = recovered_copy_path(&map);
        assert_eq!(first, dir.path().join("Coast (recovered).ssmap"));
        std::fs::write(&first, "").unwrap();
        assert_eq!(
            recovered_copy_path(&map),
            dir.path().join("Coast (recovered 2).ssmap")
        );
    }

    #[test]
    fn ops_are_due_after_the_flush_delay() {
        let mut recovery = Recovery::new(None);
        let start = Instant::now();
        assert_eq!(recovery.due_in(start), None);
        recovery.record(Vec::new(), start);
        assert_eq!(recovery.due_in(start), None, "nothing to write");
        recovery.record(
            vec![Op::Remove {
                id: starscript_core::Id::new(),
            }],
            start,
        );
        assert_eq!(recovery.due_in(start), Some(FLUSH_DELAY));
        assert_eq!(
            recovery.due_in(start + FLUSH_DELAY * 2),
            Some(Duration::ZERO)
        );
        assert!(recovery.reset().is_ok());
        assert!(!recovery.has_pending());
    }

    #[test]
    fn reset_returns_the_delete_error_and_forgets_everything() {
        let dir = tempfile::tempdir().unwrap();
        let mut recovery = Recovery::new(Some(dir.path().to_path_buf()));
        let op = Op::Remove {
            id: starscript_core::Id::new(),
        };
        recovery.record(vec![op], Instant::now());
        let map = Map::new(starscript_core::Canvas::new(
            100,
            100,
            starscript_core::Scale::new(1.0, starscript_core::DistanceUnit::Miles),
        ));
        recovery.flush(&SaveState::recovered(), &map).unwrap();
        let journal = recovery.journal_path().unwrap().to_path_buf();
        // A directory where the journal was can't be removed as a file.
        std::fs::remove_file(&journal).unwrap();
        std::fs::create_dir(&journal).unwrap();

        assert!(recovery.reset().is_err());
        assert!(recovery.journal_path().is_none());
        assert!(!recovery.has_pending());
    }
}
