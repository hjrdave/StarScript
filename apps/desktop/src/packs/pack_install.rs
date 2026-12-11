//! Adding a pack folder in the background: the work runs on a thread of its own so the window
//! keeps drawing, and the Asset packs page shows its progress and then its result.
//!
//! The file work, importing a Wonderdraft pack and installing or replacing a pack, is
//! [`PackLibrary::add_pack`] in `starscript-core`; this module runs it on a thread, makes an
//! imported pack's Silhouettes with `render`, and turns the outcome into what the page says.
//!
//! Importing a Wonderdraft pack that is already installed replaces it, once the user has
//! confirmed ([`PackLibrary::installed_import`] tells the app when to ask).
//!
//! A `.zip` file is unpacked first, on the same kind of thread, into a temporary folder
//! ([`unzip_pack`] refuses one that could write outside it). That folder is then added as any
//! other, through [`PackInstall::take_unpacked`], so the replace question and the checks are the
//! same for both, and it is removed once the install is over.
//!
//! The thread works on a copy of the library; the app reloads the packs from disk once the
//! install has succeeded, which is what the picker and open Maps see (via the sprite store).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::egui;
use starscript_core::asset::{
    AddPackError, AddStep, AddedPack, InstallProgress, PACK_MANIFEST, Pack, PackLibrary, PackRoots,
    StagingDir, TrashError, TrashPack, unzip_pack,
};
use starscript_render::pack_silhouettes;

/// What the Asset packs page says about the last Add pack.
#[derive(Clone, PartialEq, Debug)]
pub enum Status {
    /// Adding `name`; `progress` is empty until the step has counted its work.
    Installing {
        name: String,
        step: Step,
        progress: Option<InstallProgress>,
    },
    /// The pack was added.
    Done(String),
    /// A Wonderdraft pack was imported and added, or imported again in place of its old copy.
    Imported {
        message: String,
        /// The new pack's `pack.toml`, where the user fills in what is missing.
        manifest: PathBuf,
        /// What the importer could not carry over, such as the license.
        warnings: Vec<String>,
    },
    /// The pack was not added; the reason.
    Failed(String),
}

/// What a running Add pack is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// Unpacking a `.zip` file into a temporary folder.
    Unpacking,
    /// Turning a Wonderdraft pack into an Asset pack.
    Importing,
    /// Generating an imported pack's Silhouettes; the progress counts Assets.
    Silhouettes,
    /// Copying the pack into the user packs folder; the progress counts bytes.
    Copying,
}

impl Step {
    /// What the Asset packs page says while adding `name`.
    pub fn label(self, name: &str) -> String {
        match self {
            Self::Unpacking => format!("Unpacking {name}…"),
            Self::Importing => format!("Importing {name}…"),
            Self::Silhouettes => format!("Making Silhouettes for {name}…"),
            Self::Copying => format!("Adding {name}…"),
        }
    }
}

impl From<AddStep> for Step {
    fn from(step: AddStep) -> Self {
        match step {
            AddStep::Importing => Self::Importing,
            AddStep::Silhouettes => Self::Silhouettes,
            AddStep::Copying => Self::Copying,
        }
    }
}

/// Moves a pack folder to the Trash.
pub type Trash = fn(&Path) -> Result<(), TrashError>;

enum Message {
    Progress(Step, Option<InstallProgress>),
    /// A zip was unpacked: the pack folder in it, or the message to show.
    Unpacked(Result<PathBuf, String>),
    Finished(Result<Box<AddedPack>, String>),
}

/// An install in progress, or the message about the last one.
#[derive(Default)]
pub struct PackInstall {
    job: Option<Receiver<Message>>,
    status: Option<Status>,
    /// The temporary folder a zip was unpacked into, kept until its install is over.
    unpacked: Option<StagingDir>,
    /// The pack folder in `unpacked`, until the app takes it to add.
    ready: Option<PathBuf>,
}

impl PackInstall {
    /// Whether a pack is being copied.
    pub fn is_running(&self) -> bool {
        self.job.is_some()
    }

    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    /// Clears a finished install's message.
    pub fn dismiss(&mut self) {
        if !self.is_running() {
            self.status = None;
        }
    }

    /// Starts unpacking the zip file `zip` into a temporary folder, unless an install is
    /// already running. Once it is unpacked, [`take_unpacked`](Self::take_unpacked) gives the
    /// pack folder to add.
    pub fn unpack(&mut self, ctx: &egui::Context, zip: PathBuf) {
        if self.is_running() {
            return;
        }
        let name = folder_name(&zip);
        let staging = match StagingDir::new("zip") {
            Ok(staging) => staging,
            Err(err) => {
                self.status = Some(Status::Failed(format!("Couldn’t add the pack: {err}")));
                return;
            }
        };
        let into = staging.path().to_path_buf();
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("pack-unzip".into())
            .spawn(move || {
                let result =
                    unzip_pack(&zip, &into).map_err(|err| format!("Couldn’t add the pack: {err}"));
                let _ = sender.send(Message::Unpacked(result));
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.job = Some(receiver);
            self.unpacked = Some(staging);
            self.ready = None;
            self.status = Some(Status::Installing {
                name,
                step: Step::Unpacking,
                progress: None,
            });
        } else {
            self.status = Some(Status::Failed(
                "Couldn’t add the pack: the installer could not start".into(),
            ));
        }
    }

    /// The pack folder of a zip that has just been unpacked, for the app to add. It stays on
    /// disk until that install is over, or [`discard_unpacked`](Self::discard_unpacked).
    pub fn take_unpacked(&mut self) -> Option<PathBuf> {
        self.ready.take()
    }

    /// Removes the unpacked zip that was not added after all (the user declined to replace).
    pub fn discard_unpacked(&mut self) {
        if !self.is_running() {
            self.ready = None;
            self.unpacked = None;
        }
    }

    /// Starts installing the folder `source`, unless an install is already running. A
    /// Wonderdraft pack is imported first; with `replace`, an installed copy of it is replaced
    /// and handed to `replace` for the Trash. The window repaints as the work advances.
    pub fn start(
        &mut self,
        ctx: &egui::Context,
        source: PathBuf,
        library: Arc<PackLibrary>,
        roots: PackRoots,
        replace: Option<Trash>,
    ) {
        if self.is_running() {
            return;
        }
        let name = folder_name(&source);
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("pack-install".into())
            .spawn(move || {
                let mut library = (*library).clone();
                let result = add(&source, &mut library, &roots, replace, |step, progress| {
                    let _ = sender.send(Message::Progress(step.into(), progress));
                    ctx.request_repaint();
                });
                let _ = sender.send(Message::Finished(result.map(Box::new)));
                ctx.request_repaint();
            });
        if spawned.is_ok() {
            self.job = Some(receiver);
            self.status = Some(Status::Installing {
                name,
                step: Step::Copying,
                progress: None,
            });
        } else {
            self.status = Some(Status::Failed(
                "Couldn’t add the pack: the installer could not start".into(),
            ));
        }
    }

    /// Takes in what the install has reported. Returns the pack once it has been installed.
    pub fn poll(&mut self) -> Option<Pack> {
        let job = self.job.as_ref()?;
        let mut installed = None;
        loop {
            match job.try_recv() {
                Ok(Message::Progress(now, counted)) => {
                    if let Some(Status::Installing { step, progress, .. }) = &mut self.status {
                        *step = now;
                        *progress = counted;
                    }
                }
                Ok(Message::Unpacked(result)) => {
                    self.job = None;
                    match result {
                        Ok(folder) => {
                            self.status = None;
                            self.ready = Some(folder);
                        }
                        Err(message) => {
                            self.unpacked = None;
                            self.status = Some(Status::Failed(message));
                        }
                    }
                    break;
                }
                Ok(Message::Finished(result)) => {
                    self.job = None;
                    self.unpacked = None;
                    self.status = Some(match result {
                        Ok(installed_pack) => {
                            let AddedPack {
                                pack,
                                warnings,
                                replaced,
                            } = *installed_pack;
                            let status = finished_status(&pack, warnings, replaced);
                            installed = Some(pack);
                            status
                        }
                        Err(message) => Status::Failed(message),
                    });
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // The thread ended without an answer.
                    self.job = None;
                    self.unpacked = None;
                    self.status = Some(Status::Failed(
                        "Couldn’t add the pack: the installer stopped unexpectedly".into(),
                    ));
                    break;
                }
            }
        }
        installed
    }
}

/// What the page says about the installed `pack`; `warnings` are there for an imported one.
fn finished_status(pack: &Pack, warnings: Option<Vec<String>>, replaced: bool) -> Status {
    let assets = match pack.asset_count() {
        1 => "1 Asset".to_owned(),
        n => format!("{n} Assets"),
    };
    match warnings {
        None => Status::Done(format!("Added “{}” with {assets}", pack.name)),
        Some(warnings) => Status::Imported {
            message: format!(
                "{} the Wonderdraft pack “{}” with {assets}. What it couldn’t carry over:",
                if replaced {
                    "Imported again, in place of the old copy,"
                } else {
                    "Imported"
                },
                pack.name
            ),
            manifest: pack.dir.join(PACK_MANIFEST),
            warnings,
        },
    }
}

/// Adds the folder `source` to `library`, making an imported pack's Silhouettes with
/// `render`. The error is the message to show.
fn add(
    source: &Path,
    library: &mut PackLibrary,
    roots: &PackRoots,
    replace: Option<Trash>,
    progress: impl FnMut(AddStep, Option<InstallProgress>),
) -> Result<AddedPack, String> {
    let mut silhouettes = |dir: &Path, done: &mut dyn FnMut()| {
        pack_silhouettes::generate_for_pack(dir, pack_silhouettes::Options::default(), |_, _| {
            done();
        })
        .map(|_| ())
        .map_err(Into::into)
    };
    library
        .add_pack(
            source,
            roots,
            replace.as_ref().map(|trash| trash as TrashPack<'_>),
            &mut silhouettes,
            progress,
        )
        .map_err(|err| add_message(&err))
}

/// What the page says when adding a pack failed.
fn add_message(err: &AddPackError) -> String {
    match err {
        AddPackError::Import(err) => format!("Couldn’t import the Wonderdraft pack: {err}"),
        AddPackError::Install(err) => format!("Couldn’t add the pack: {err}"),
    }
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// How far a running install has got, 0 to 1; `None` while the files are not counted yet.
pub fn progress_fraction(progress: Option<InstallProgress>) -> Option<f32> {
    let progress = progress?;
    (progress.total > 0).then(|| (progress.copied as f32 / progress.total as f32).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fraction_is_empty_until_files_are_counted() {
        assert_eq!(progress_fraction(None), None);
        let none = InstallProgress {
            copied: 0,
            total: 0,
        };
        assert_eq!(progress_fraction(Some(none)), None);
        let half = InstallProgress {
            copied: 5,
            total: 10,
        };
        assert_eq!(progress_fraction(Some(half)), Some(0.5));
    }

    /// Polls `install` until the zip it is unpacking is ready.
    fn unpacked(install: &mut PackInstall) -> PathBuf {
        for _ in 0..500 {
            install.poll();
            if let Some(folder) = install.take_unpacked() {
                return folder;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the zip was not unpacked");
    }

    #[test]
    fn an_unpacked_zip_stays_until_it_is_discarded() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("Lapis.zip");
        let mut writer = zip::ZipWriter::new(std::fs::File::create(&zip).unwrap());
        writer
            .start_file("lapis/pack.toml", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"").unwrap();
        writer.finish().unwrap();

        let mut install = PackInstall::default();
        install.unpack(&egui::Context::default(), zip);
        assert!(matches!(
            install.status(),
            Some(Status::Installing {
                step: Step::Unpacking,
                ..
            })
        ));
        let folder = unpacked(&mut install);
        assert!(folder.ends_with("Lapis/lapis"));
        assert!(folder.join(PACK_MANIFEST).is_file());
        // Kept while the app decides, then removed with its temporary folder.
        install.discard_unpacked();
        assert!(!folder.exists());
        assert!(!folder.parent().unwrap().exists());
    }

    #[test]
    fn a_zip_that_cannot_be_unpacked_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("Broken.zip");
        std::fs::write(&zip, "not a zip").unwrap();
        let mut install = PackInstall::default();
        install.unpack(&egui::Context::default(), zip);
        for _ in 0..500 {
            install.poll();
            if !install.is_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        match install.status() {
            Some(Status::Failed(message)) => {
                assert!(message.contains("can’t be read as a zip"), "{message}");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(install.take_unpacked().is_none());
    }

    #[test]
    fn a_failed_add_says_which_kind_of_pack_failed() {
        let dir = tempfile::tempdir().unwrap();
        let roots = PackRoots {
            built_in: dir.path().join("builtin"),
            user: Some(dir.path().join("user")),
        };
        let mut library = PackLibrary::default();
        let empty = dir.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let err = add(&empty, &mut library, &roots, None, |_, _| {}).unwrap_err();
        assert!(err.starts_with("Couldn’t add the pack: "), "{err}");
        let wonderdraft = dir.path().join("Wonderdraft Pack");
        std::fs::create_dir_all(wonderdraft.join("sprites/trees")).unwrap();
        let err = add(&wonderdraft, &mut library, &roots, None, |_, _| {}).unwrap_err();
        assert!(
            err.starts_with("Couldn’t import the Wonderdraft pack: "),
            "{err}"
        );
    }

    #[test]
    fn each_step_says_what_it_is_doing() {
        assert_eq!(Step::Importing.label("Lapis"), "Importing Lapis…");
        assert_eq!(
            Step::Silhouettes.label("Lapis"),
            "Making Silhouettes for Lapis…"
        );
        assert_eq!(Step::Copying.label("Lapis"), "Adding Lapis…");
        assert_eq!(Step::Unpacking.label("Lapis.zip"), "Unpacking Lapis.zip…");
    }
}
