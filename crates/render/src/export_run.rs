//! One PNG export from start to finish: an [`ExportJob`] stepped to the end, its progress and
//! time left, and the credits file written beside the PNG once it is in place. Needs no
//! window; StarScript Desktop steps it once per frame behind a progress dialog, and a script
//! can step it in a loop.

use std::fmt::Display;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use starscript_core::{ExportSize, credits_file_path};

use crate::export_job::{ExportContext, ExportJob, ExportStep};
use crate::tiled::ExportStatus;

/// What one step of an export came to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ExportOutcome {
    /// The export goes on; step it again.
    Running(ExportStatus),
    /// The PNG is in place at the run's destination. The number is how many Assets the
    /// credits file written beside it credits; `None` when no credits file was written.
    Finished(ExportSize, Option<usize>),
    /// The export stopped; nothing was left at the destination.
    Failed(String),
}

/// A job that can be stopped. [`ExportJob`] in the app; a stand-in in tests.
pub trait Stoppable {
    /// Stops the job, leaving no partial file.
    fn cancel(self);
}

impl Stoppable for ExportJob {
    fn cancel(self) {
        ExportJob::cancel(self);
    }
}

/// The credits file an export writes beside its PNG, `<name>.credits.txt`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CreditsFile {
    /// The file's text.
    pub text: String,
    /// How many credit-required Assets the text credits.
    pub assets: usize,
}

/// One export in progress.
pub struct ExportRun<J = ExportJob> {
    job: Option<J>,
    dest: PathBuf,
    status: ExportStatus,
    /// `<name>.credits.txt`, written once the PNG is in place.
    credits_file: Option<CreditsFile>,
    /// When the first tile began rendering, for the time left.
    rendering_since: Option<Instant>,
}

impl ExportRun<ExportJob> {
    /// Advances the export by one step of its job, drawing from `cx`. Once it finishes, the
    /// credits file is written beside the PNG.
    pub fn step(&mut self, cx: &mut ExportContext) -> ExportOutcome {
        self.step_with(|job| job.step(cx))
    }
}

impl<J: Stoppable> ExportRun<J> {
    /// A run of `job`, which writes the PNG at `dest`, and `credits_file` beside it.
    pub fn new(job: J, dest: PathBuf, credits_file: Option<CreditsFile>) -> Self {
        Self {
            job: Some(job),
            dest,
            status: ExportStatus::WaitingForDerivedData,
            credits_file,
            rendering_since: None,
        }
    }

    /// The time the rest of the tiles should take, once enough have rendered to tell.
    pub fn time_left(&self) -> Option<Duration> {
        match (self.status, self.rendering_since) {
            (ExportStatus::Rendering { done, total }, Some(since)) => {
                estimate_time_left(since.elapsed(), done, total)
            }
            _ => None,
        }
    }

    /// The PNG the run writes.
    pub fn dest(&self) -> &Path {
        &self.dest
    }

    /// Where the export stood after its last step.
    pub fn status(&self) -> ExportStatus {
        self.status
    }

    /// Whether the run has ended, by finishing, failing or being canceled.
    pub fn is_over(&self) -> bool {
        self.job.is_none()
    }

    /// Advances the export by one `step` of its job. Call once per frame while the run is
    /// not over. Once it finishes, the credits file is written beside the PNG.
    pub fn step_with<E: Display>(
        &mut self,
        step: impl FnOnce(&mut J) -> Result<ExportStep, E>,
    ) -> ExportOutcome {
        let Some(job) = self.job.as_mut() else {
            return ExportOutcome::Failed("the export is not running".into());
        };
        match step(job) {
            Ok(ExportStep::Working(status)) => {
                self.status = status;
                if matches!(status, ExportStatus::Rendering { .. })
                    && self.rendering_since.is_none()
                {
                    self.rendering_since = Some(Instant::now());
                }
                ExportOutcome::Running(status)
            }
            Ok(ExportStep::Finished(size)) => {
                self.job = None;
                match self.write_credits_file() {
                    Ok(credited) => ExportOutcome::Finished(size, credited),
                    Err(err) => ExportOutcome::Failed(format!(
                        "the PNG was saved, but the credits file was not: {err}"
                    )),
                }
            }
            Err(err) => {
                self.job = None;
                ExportOutcome::Failed(err.to_string())
            }
        }
    }

    /// Stops the export. No PNG, and no credits file, is written.
    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.cancel();
        }
    }

    /// Writes the credits file, if the run has one. Returns how many Assets it credits, or
    /// `None` when there was no file to write.
    fn write_credits_file(&self) -> std::io::Result<Option<usize>> {
        match &self.credits_file {
            Some(file) => {
                std::fs::write(credits_file_path(&self.dest), &file.text)?;
                Ok(Some(file.assets))
            }
            None => Ok(None),
        }
    }
}

/// How long the rest of the tiles will take, going by the `elapsed` time the first `done`
/// took. `None` before a tile is done.
pub fn estimate_time_left(elapsed: Duration, done: u32, total: u32) -> Option<Duration> {
    if done == 0 || done > total {
        return None;
    }
    Some(elapsed.mul_f64(f64::from(total - done) / f64::from(done)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Fake {
        canceled: Rc<Cell<bool>>,
    }

    impl Stoppable for Fake {
        fn cancel(self) {
            self.canceled.set(true);
        }
    }

    fn run(credits: Option<&str>, dest: &Path) -> (ExportRun<Fake>, Rc<Cell<bool>>) {
        let canceled = Rc::new(Cell::new(false));
        let fake = Fake {
            canceled: canceled.clone(),
        };
        (
            ExportRun::new(
                fake,
                dest.to_owned(),
                credits.map(|text| CreditsFile {
                    text: text.to_owned(),
                    assets: text.lines().count(),
                }),
            ),
            canceled,
        )
    }

    fn size() -> ExportSize {
        ExportSize {
            width: 10,
            height: 10,
            dpi: None,
            warn_large: false,
        }
    }

    fn work(status: ExportStatus) -> Result<ExportStep, String> {
        Ok(ExportStep::Working(status))
    }

    #[test]
    fn a_rebuild_shows_waiting_then_tiles_then_finishes() {
        let (mut run, _) = run(None, Path::new("/x/a.png"));
        assert_eq!(run.status(), ExportStatus::WaitingForDerivedData);
        let waiting = run.step_with(|_| work(ExportStatus::WaitingForDerivedData));
        assert_eq!(
            waiting,
            ExportOutcome::Running(ExportStatus::WaitingForDerivedData)
        );
        let first = run.step_with(|_| work(ExportStatus::Rendering { done: 0, total: 2 }));
        assert_eq!(
            first,
            ExportOutcome::Running(ExportStatus::Rendering { done: 0, total: 2 })
        );
        let second = run.step_with(|_| work(ExportStatus::Rendering { done: 1, total: 2 }));
        assert_eq!(
            second,
            ExportOutcome::Running(ExportStatus::Rendering { done: 1, total: 2 })
        );
        assert!(!run.is_over());
        let done = run.step_with(|_| Ok::<_, String>(ExportStep::Finished(size())));
        assert_eq!(done, ExportOutcome::Finished(size(), None));
        assert!(run.is_over());
    }

    #[test]
    fn each_call_takes_exactly_one_step() {
        let (mut run, _) = run(None, Path::new("/x/a.png"));
        let steps = Cell::new(0);
        run.step_with(|_| {
            steps.set(steps.get() + 1);
            work(ExportStatus::WaitingForDerivedData)
        });
        assert_eq!(steps.get(), 1);
    }

    #[test]
    fn cancel_stops_the_job_and_ends_the_run() {
        let (mut run, canceled) = run(Some("credits\n"), Path::new("/x/a.png"));
        run.step_with(|_| work(ExportStatus::Rendering { done: 1, total: 4 }));
        run.cancel();
        assert!(canceled.get());
        assert!(run.is_over());
        // Nothing steps a canceled run.
        let outcome = run.step_with(|_| work(ExportStatus::WaitingForDerivedData));
        assert!(matches!(outcome, ExportOutcome::Failed(_)));
    }

    #[test]
    fn an_error_ends_the_run_without_canceling() {
        let (mut run, canceled) = run(None, Path::new("/x/a.png"));
        let outcome = run.step_with(|_| Err::<ExportStep, _>("disk full"));
        assert_eq!(outcome, ExportOutcome::Failed("disk full".into()));
        assert!(run.is_over());
        assert!(!canceled.get());
    }

    #[test]
    fn finishing_writes_the_credits_file_but_canceling_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("world.png");
        let (mut finished, _) = run(Some("Sword by Lorc\n"), &dest);
        finished.step_with(|_| Ok::<_, String>(ExportStep::Finished(size())));
        let text = std::fs::read_to_string(dir.path().join("world.credits.txt")).unwrap();
        assert_eq!(text, "Sword by Lorc\n");

        let other = dir.path().join("other.png");
        let (mut canceled, _) = run(Some("Sword by Lorc\n"), &other);
        canceled.cancel();
        assert!(!dir.path().join("other.credits.txt").exists());
    }

    #[test]
    fn a_finished_run_counts_the_credited_assets_only_when_it_wrote_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("world.png");
        let (mut credited, _) = run(Some("Sword by Lorc\nShield by Lorc\n"), &dest);
        let done = credited.step_with(|_| Ok::<_, String>(ExportStep::Finished(size())));
        assert_eq!(done, ExportOutcome::Finished(size(), Some(2)));

        let (mut plain, _) = run(None, &dir.path().join("plain.png"));
        let done = plain.step_with(|_| Ok::<_, String>(ExportStep::Finished(size())));
        assert_eq!(done, ExportOutcome::Finished(size(), None));
    }

    #[test]
    fn a_credits_file_that_fails_to_write_is_not_claimed() {
        let dir = tempfile::tempdir().unwrap();
        // The folder for the PNG does not exist, so the credits file can't be written.
        let dest = dir.path().join("missing").join("world.png");
        let (mut run, _) = run(Some("Sword by Lorc\n"), &dest);
        let outcome = run.step_with(|_| Ok::<_, String>(ExportStep::Finished(size())));
        assert!(matches!(outcome, ExportOutcome::Failed(_)), "{outcome:?}");
    }

    #[test]
    fn the_time_left_scales_with_the_tiles_still_to_render() {
        let elapsed = Duration::from_secs(10);
        assert_eq!(estimate_time_left(elapsed, 0, 4), None);
        assert_eq!(
            estimate_time_left(elapsed, 1, 4),
            Some(Duration::from_secs(30))
        );
        assert_eq!(estimate_time_left(elapsed, 4, 4), Some(Duration::ZERO));
        assert_eq!(estimate_time_left(elapsed, 5, 4), None);
    }
}
