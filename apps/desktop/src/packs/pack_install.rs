//! Adding a pack folder in the background: the copy runs on a thread of its own so the window
//! keeps drawing, and the Asset packs page shows its progress and then its result.
//!
//! A folder with no `pack.toml` that is a Wonderdraft pack is imported first (issue 602): the
//! importer writes it as an Asset pack in a temporary folder, its Silhouettes are generated
//! there, and that folder is then installed like any other. What the importer could not carry
//! over, such as the licence, is listed in the result for the user to fill in by hand.
//!
//! Importing a Wonderdraft pack that is already installed replaces it, once the user has
//! confirmed ([`installed_import`] tells the app when to ask): the fresh import goes in under the
//! same id, so Stamps keep finding their Assets, and the old folder goes to the Trash.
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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::egui;
use starscript_core::asset::{
    InstallError, InstallProgress, PACK_MANIFEST, Pack, PackLibrary, PackRoots, TrashError,
    WonderdraftError, WonderdraftImport, plan_import, unzip_pack, wonderdraft_pack_id,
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
        /// What the importer could not carry over, such as the licence.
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

/// A finished install: the pack, and for an imported one what it could not carry over.
struct Installed {
    pack: Pack,
    warnings: Option<Vec<String>>,
    /// Whether it replaced an installed copy.
    replaced: bool,
}

/// Moves a pack folder to the Trash.
pub type Trash = fn(&Path) -> Result<(), TrashError>;

enum Message {
    Progress(Step, Option<InstallProgress>),
    /// A zip was unpacked: the pack folder in it, or the message to show.
    Unpacked(Result<PathBuf, String>),
    Finished(Result<Box<Installed>, String>),
}

/// An install in progress, or the message about the last one.
#[derive(Default)]
pub struct PackInstall {
    job: Option<Receiver<Message>>,
    status: Option<Status>,
    /// The temporary folder a zip was unpacked into, kept until its install is over.
    unpacked: Option<Staging>,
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
        let staging = match Staging::new("zip") {
            Ok(staging) => staging,
            Err(err) => {
                self.status = Some(Status::Failed(format!("Couldn’t add the pack: {err}")));
                return;
            }
        };
        let into = staging.0.clone();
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
                    let _ = sender.send(Message::Progress(step, progress));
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
                            let Installed {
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

/// Adds the folder `source` to `library`: imports it first if it is a Wonderdraft pack, and
/// installs it as it is otherwise. The error is the message to show.
fn add(
    source: &Path,
    library: &mut PackLibrary,
    roots: &PackRoots,
    replace: Option<Trash>,
    mut progress: impl FnMut(Step, Option<InstallProgress>),
) -> Result<Installed, String> {
    match wonderdraft_plan(source) {
        Some(plan) => {
            progress(Step::Importing, None);
            let plan =
                plan.map_err(|err| format!("Couldn’t import the Wonderdraft pack: {err}"))?;
            let replaced = replace.is_some() && library.pack(&plan.pack_id).is_some();
            import(&plan, library, roots, replace, progress)
                .map(|pack| Installed {
                    pack,
                    warnings: Some(plan.warnings.clone()),
                    replaced,
                })
                .map_err(|err| format!("Couldn’t import the Wonderdraft pack: {err}"))
        }
        None => library
            .install_pack(source, roots, |copied| {
                progress(Step::Copying, Some(copied));
            })
            .map(|pack| Installed {
                pack,
                warnings: None,
                replaced: false,
            })
            .map_err(|err| format!("Couldn’t add the pack: {err}")),
    }
}

/// The import of `source` if it is a Wonderdraft pack rather than an Asset pack: it has no
/// `pack.toml`, and holds a `sprites` folder or a folder that does. `None` for any other folder,
/// which is installed (or refused) as an Asset pack.
fn wonderdraft_plan(source: &Path) -> Option<Result<WonderdraftImport, WonderdraftError>> {
    if !source.is_dir() || source.join(PACK_MANIFEST).is_file() {
        return None;
    }
    match plan_import(source) {
        Err(WonderdraftError::NotAPack { .. }) => None,
        plan => Some(plan),
    }
}

/// The id of the Wonderdraft pack in `source` if that pack is installed and adding `source`
/// again would replace it: the app asks first. `None` for an Asset pack folder, a pack that is
/// not installed, or one built into the app (which is refused as a duplicate instead).
pub fn installed_import(source: &Path, library: &PackLibrary, roots: &PackRoots) -> Option<String> {
    if !source.is_dir() || source.join(PACK_MANIFEST).is_file() {
        return None;
    }
    let id = wonderdraft_pack_id(source).ok()?;
    library.can_delete(&id, roots).then_some(id)
}

/// Writes `plan` to a temporary folder, generates its Silhouettes there, and installs it, in
/// place of an installed copy with `replace`.
fn import(
    plan: &WonderdraftImport,
    library: &mut PackLibrary,
    roots: &PackRoots,
    replace: Option<Trash>,
    mut progress: impl FnMut(Step, Option<InstallProgress>),
) -> Result<Pack, String> {
    // Refuse a pack that is already in before doing the work, unless it is to be replaced.
    if replace.is_none()
        && let Some(existing) = library.pack(&plan.pack_id)
    {
        return Err(InstallError::DuplicateId {
            id: plan.pack_id.clone(),
            existing: existing.dir.clone(),
        }
        .to_string());
    }
    let staging = Staging::new(&plan.pack_id).map_err(|err| err.to_string())?;
    plan.write(&staging.0).map_err(|err| err.to_string())?;
    let total = plan.files.len() as u64;
    let mut done = 0;
    progress(
        Step::Silhouettes,
        Some(InstallProgress { copied: 0, total }),
    );
    pack_silhouettes::generate_for_pack(
        &staging.0,
        pack_silhouettes::Options::default(),
        |_, _| {
            done += 1;
            progress(
                Step::Silhouettes,
                Some(InstallProgress {
                    copied: done,
                    total,
                }),
            );
        },
    )
    .map_err(|err| format!("its Silhouettes could not be made: {err}"))?;
    let copying = |copied| progress(Step::Copying, Some(copied));
    match replace {
        Some(trash) => library.replace_pack(&staging.0, roots, trash, copying),
        None => library.install_pack(&staging.0, roots, copying),
    }
    .map_err(|err| err.to_string())
}

/// A temporary folder an imported pack is written to before it is installed, removed when
/// dropped. It is outside the user packs folder, so a half-written pack is never loaded. Each
/// import gets its own folder, so two imports of the same pack at once don't share one.
struct Staging(PathBuf);

/// Numbers this process's staging folders.
static NEXT_STAGING: AtomicU64 = AtomicU64::new(0);

impl Staging {
    fn new(pack_id: &str) -> std::io::Result<Self> {
        Self::in_dir(&std::env::temp_dir(), pack_id)
    }

    /// A staging folder in `parent`: `starscript-import-<process>-<n>-<pack_id>`.
    fn in_dir(parent: &Path, pack_id: &str) -> std::io::Result<Self> {
        let n = NEXT_STAGING.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(
            "starscript-import-{}-{n}-{pack_id}",
            std::process::id()
        ));
        // Left over from an import that was cut short.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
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

    #[test]
    fn only_a_folder_without_a_manifest_is_taken_for_a_wonderdraft_pack() {
        let dir = tempfile::tempdir().unwrap();
        // An Asset pack, even one that also has a `sprites` folder, is installed as it is.
        let pack = dir.path().join("asset-pack");
        std::fs::create_dir_all(pack.join("sprites/trees")).unwrap();
        std::fs::write(pack.join(PACK_MANIFEST), "").unwrap();
        assert!(wonderdraft_plan(&pack).is_none());
        // A folder that is neither is left to the install to refuse.
        let other = dir.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert!(wonderdraft_plan(&other).is_none());
        assert!(wonderdraft_plan(&dir.path().join("missing")).is_none());
        // A Wonderdraft pack is imported, and its errors are the importer's.
        let wonderdraft = dir.path().join("Wonderdraft Pack");
        std::fs::create_dir_all(wonderdraft.join("sprites/trees")).unwrap();
        assert!(matches!(
            wonderdraft_plan(&wonderdraft),
            Some(Err(WonderdraftError::NoArt { .. }))
        ));
    }

    #[test]
    fn two_stagings_of_one_pack_get_their_own_folders() {
        let dir = tempfile::tempdir().unwrap();
        let first = Staging::in_dir(dir.path(), "lapis").unwrap();
        let second = Staging::in_dir(dir.path(), "lapis").unwrap();
        assert_ne!(first.0, second.0);
        std::fs::write(first.0.join("art.png"), "").unwrap();
        drop(second);
        // Dropping one leaves the other's files alone.
        assert!(first.0.join("art.png").is_file());
        let path = first.0.clone();
        drop(first);
        assert!(!path.exists());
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
