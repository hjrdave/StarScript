//! Installing and deleting user packs, built-in protection, and usage counts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use starscript_core::asset::{DeleteError, InstallError, PackLibrary, PackRoots};
use starscript_core::{
    Canvas, DistanceUnit, Group, Id, Map, Node, Object, ObjectKind, Op, Scale, Stamp, Subtree,
};

fn write_pack(dir: &Path, id: &str) {
    std::fs::create_dir_all(dir.join("art")).unwrap();
    let manifest = format!(
        "[pack]\nid = \"{id}\"\nname = \"Pack {id}\"\nlicense = \"CC0-1.0\"\ncredits = \"Test credits\"\n\
         modified = \"2026-01-01\"\nauthor = \"A\"\n\n[[asset]]\nid = \"one\"\nname = \"One\"\n\
         category = \"c\"\nfile = \"art/one.svg\"\nanchor = [0.5, 0.5]\nwidth = 8\n"
    );
    std::fs::write(dir.join("pack.toml"), manifest).unwrap();
    std::fs::write(dir.join("art/one.svg"), "<svg/>").unwrap();
}

struct Setup {
    _tmp: tempfile::TempDir,
    roots: PackRoots,
    incoming: PathBuf,
}

fn setup() -> (Setup, PackLibrary) {
    let tmp = tempfile::tempdir().unwrap();
    let built_in = tmp.path().join("builtin");
    let user = tmp.path().join("user");
    write_pack(&built_in.join("core"), "core");
    let roots = PackRoots {
        built_in,
        user: Some(user),
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert_eq!(problems, []);
    let incoming = tmp.path().join("incoming");
    (
        Setup {
            _tmp: tmp,
            roots,
            incoming,
        },
        library,
    )
}

#[test]
fn installing_copies_the_pack_and_reports_progress() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    let steps = RefCell::new(Vec::new());
    let pack = library
        .install_pack(&s.incoming, &s.roots, |p| steps.borrow_mut().push(p))
        .unwrap();
    assert_eq!(pack.id, "mine");
    assert!(!pack.is_built_in());
    assert_eq!(pack.asset_count(), 1);
    let user = s.roots.user.as_ref().unwrap();
    assert!(user.join("mine/art/one.svg").is_file());
    assert!(library.pack("mine").is_some());
    let steps = steps.into_inner();
    let last = steps.last().unwrap();
    assert_eq!(last.copied, last.total);
    assert!(last.total > 0);
    let (reloaded, problems) = PackLibrary::load(&s.roots);
    assert_eq!(problems, []);
    assert!(reloaded.pack("mine").is_some());
}

#[test]
fn install_failures_say_why_and_leave_nothing_behind() {
    let (s, mut library) = setup();
    let user = s.roots.user.clone().unwrap();

    let file = s.incoming.with_extension("zip");
    std::fs::write(&file, "zip").unwrap();
    assert!(matches!(
        library.install_pack(&file, &s.roots, |_| {}),
        Err(InstallError::UnsupportedFormat(_))
    ));

    std::fs::create_dir_all(&s.incoming).unwrap();
    assert!(matches!(
        library.install_pack(&s.incoming, &s.roots, |_| {}),
        Err(InstallError::MissingManifest(_))
    ));

    std::fs::write(s.incoming.join("pack.toml"), "not toml [").unwrap();
    assert!(matches!(
        library.install_pack(&s.incoming, &s.roots, |_| {}),
        Err(InstallError::InvalidManifest(_))
    ));

    write_pack(&s.incoming, "core");
    let err = library
        .install_pack(&s.incoming, &s.roots, |_| {})
        .unwrap_err();
    assert!(matches!(err, InstallError::DuplicateId { .. }), "{err}");
    assert!(err.to_string().contains("`core`"));

    assert!(!user.exists() || std::fs::read_dir(&user).unwrap().next().is_none());
    assert_eq!(library.packs().len(), 1);
}

#[test]
fn user_packs_are_trashed_and_removed() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    library.install_pack(&s.incoming, &s.roots, |_| {}).unwrap();
    assert!(library.can_delete("mine", &s.roots));
    let trashed = RefCell::new(None);
    library
        .delete_pack("mine", &s.roots, |dir| {
            *trashed.borrow_mut() = Some(dir.to_path_buf());
            std::fs::remove_dir_all(dir).map_err(Into::into)
        })
        .unwrap();
    assert!(trashed.into_inner().unwrap().ends_with("mine"));
    assert!(library.pack("mine").is_none());
    assert!(matches!(
        library.delete_pack("mine", &s.roots, |_| Ok(())),
        Err(DeleteError::NotFound(_))
    ));
}

#[test]
fn a_failed_trash_keeps_the_pack() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    library.install_pack(&s.incoming, &s.roots, |_| {}).unwrap();
    let err = library
        .delete_pack("mine", &s.roots, |_| Err("no trash".into()))
        .unwrap_err();
    assert!(matches!(&err, DeleteError::Trash(cause) if cause.to_string() == "no trash"));
    assert_eq!(
        err.to_string(),
        "cannot move the pack to the Trash: no trash"
    );
    assert!(library.pack("mine").is_some());
}

#[test]
fn built_in_packs_cannot_be_deleted() {
    let (s, mut library) = setup();
    assert!(library.pack("core").unwrap().is_built_in());
    assert!(!library.can_delete("core", &s.roots));
    let err = library
        .delete_pack("core", &s.roots, |_| {
            panic!("must not trash a built-in pack")
        })
        .unwrap_err();
    assert!(matches!(&err, DeleteError::BuiltIn(id) if id == "core"));
    assert!(library.pack("core").is_some());
}

#[test]
fn a_user_pack_inside_the_built_in_folder_cannot_be_deleted() {
    let (s, _) = setup();
    // Loaded as a user pack, but it lives in the real built-in folder.
    let (mut user_loaded, _) = PackLibrary::load(&PackRoots {
        built_in: s.roots.built_in.join("nowhere"),
        user: Some(s.roots.built_in.clone()),
    });
    assert!(!user_loaded.pack("core").unwrap().is_built_in());
    let err = user_loaded
        .delete_pack("core", &s.roots, |_| panic!("must not trash"))
        .unwrap_err();
    assert!(matches!(&err, DeleteError::BuiltIn(id) if id == "core"));
}

#[test]
fn usage_counts_stamps_of_the_pack() {
    let (_s, library) = setup();
    let mut map = Map::new(Canvas::new(64, 64, Scale::new(1.0, DistanceUnit::Miles)));
    let group = Id::new();
    map.apply(Op::Insert {
        parent: None,
        index: 0,
        subtree: Subtree {
            id: group,
            node: Node::Group(Group::new("L")),
            children: Vec::new(),
        },
    })
    .unwrap();
    for asset in ["core/one", "core/one", "other/two"] {
        let index = map.children(Some(group)).len();
        map.apply(Op::Insert {
            parent: Some(group),
            index,
            subtree: Subtree {
                id: Id::new(),
                node: Node::Object(Object::new(ObjectKind::Stamp(Stamp::new(
                    asset.parse().unwrap(),
                    [0.0, 0.0],
                )))),
                children: Vec::new(),
            },
        })
        .unwrap();
    }
    assert_eq!(library.pack_usage(&map, "core"), 2);
    assert_eq!(library.pack_usage(&map, "other"), 1);
    assert_eq!(library.pack_usage(&map, "none"), 0);
    assert_eq!(library.pack_assets_used(&map, "core").len(), 1);
}

#[test]
fn install_copies_only_the_manifest_its_files_and_top_level_files() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    std::fs::write(s.incoming.join("LICENSE"), "CC0").unwrap();
    std::fs::create_dir_all(s.incoming.join("unrelated/deep")).unwrap();
    std::fs::write(s.incoming.join("unrelated/deep/big.bin"), "x").unwrap();
    std::fs::write(s.incoming.join("art/unused.svg"), "<svg/>").unwrap();
    library.install_pack(&s.incoming, &s.roots, |_| {}).unwrap();
    let installed = s.roots.user.as_ref().unwrap().join("mine");
    assert!(installed.join("pack.toml").is_file());
    assert!(installed.join("art/one.svg").is_file());
    assert!(installed.join("LICENSE").is_file());
    assert!(!installed.join("unrelated").exists());
    assert!(!installed.join("art/unused.svg").exists());
}

#[cfg(unix)]
#[test]
fn a_pack_file_that_is_a_link_is_refused() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    let outside = s.incoming.with_file_name("secret.svg");
    std::fs::write(&outside, "<svg/>").unwrap();
    std::fs::remove_file(s.incoming.join("art/one.svg")).unwrap();
    std::os::unix::fs::symlink(&outside, s.incoming.join("art/one.svg")).unwrap();
    let err = library
        .install_pack(&s.incoming, &s.roots, |_| {})
        .unwrap_err();
    assert!(err.to_string().contains("is a link"), "{err}");
    assert!(!s.roots.user.as_ref().unwrap().join("mine").exists());

    // The same pack placed straight in the user packs folder doesn't load either.
    let user = s.roots.user.clone().unwrap();
    std::fs::create_dir_all(&user).unwrap();
    std::fs::rename(&s.incoming, user.join("mine")).unwrap();
    let (reloaded, problems) = PackLibrary::load(&s.roots);
    assert!(reloaded.pack("mine").is_none());
    assert!(!problems.is_empty());
}

#[cfg(unix)]
#[test]
fn a_pack_file_through_a_linked_folder_is_refused() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    let elsewhere = s.incoming.with_file_name("elsewhere");
    std::fs::rename(s.incoming.join("art"), &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, s.incoming.join("art")).unwrap();
    let err = library
        .install_pack(&s.incoming, &s.roots, |_| {})
        .unwrap_err();
    assert!(err.to_string().contains("outside the pack folder"), "{err}");
}

#[test]
fn a_pack_over_the_size_limit_is_refused_before_copying() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    // A sparse file: its length counts, but it takes no disk space.
    let big = std::fs::File::create(s.incoming.join("huge.bin")).unwrap();
    big.set_len(starscript_core::asset::MAX_PACK_BYTES + 1)
        .unwrap();
    assert!(matches!(
        library.install_pack(&s.incoming, &s.roots, |_| {}),
        Err(InstallError::TooLarge { .. })
    ));
    let user = s.roots.user.as_ref().unwrap();
    assert!(!user.join("mine").exists());
    assert!(!user.join(".installing-mine").exists());
}

#[test]
fn a_pack_with_too_many_files_is_refused() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    for n in 0..=starscript_core::asset::MAX_PACK_FILES {
        std::fs::write(s.incoming.join(format!("{n}.txt")), "").unwrap();
    }
    assert!(matches!(
        library.install_pack(&s.incoming, &s.roots, |_| {}),
        Err(InstallError::TooManyFiles)
    ));
}

/// A trash that moves the folder into `bin`.
fn trash_into(
    bin: &Path,
) -> impl FnOnce(&Path) -> Result<(), starscript_core::asset::TrashError> + '_ {
    move |dir: &Path| {
        std::fs::create_dir_all(bin)?;
        std::fs::rename(dir, bin.join(dir.file_name().unwrap()))?;
        Ok(())
    }
}

#[test]
fn replacing_a_user_pack_installs_the_new_copy_and_trashes_the_old() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    library.install_pack(&s.incoming, &s.roots, |_| {}).unwrap();
    let user = s.roots.user.clone().unwrap();
    // The user edited the installed copy; the new one has another Asset name.
    std::fs::write(user.join("mine/notes.txt"), "mine").unwrap();
    let manifest = std::fs::read_to_string(s.incoming.join("pack.toml")).unwrap();
    std::fs::write(
        s.incoming.join("pack.toml"),
        manifest.replace("name = \"One\"", "name = \"Uno\""),
    )
    .unwrap();

    let bin = s.incoming.parent().unwrap().join("bin");
    let pack = library
        .replace_pack(&s.incoming, &s.roots, trash_into(&bin), |_| {})
        .unwrap();
    assert_eq!(pack.asset("one").unwrap().name, "Uno");
    assert_eq!(
        library.pack("mine").unwrap().asset("one").unwrap().name,
        "Uno"
    );
    assert!(user.join("mine/art/one.svg").is_file());
    assert!(
        !user.join("mine/notes.txt").exists(),
        "the old folder is gone"
    );
    assert!(bin.join("mine/notes.txt").is_file(), "into the Trash");
    let names: Vec<_> = std::fs::read_dir(&user)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["mine"], "no staging folder is left");
    let (reloaded, problems) = PackLibrary::load(&s.roots);
    assert_eq!(problems, []);
    assert_eq!(
        reloaded.pack("mine").unwrap().asset("one").unwrap().name,
        "Uno"
    );
}

#[test]
fn replacing_a_pack_that_is_not_installed_installs_it() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    let pack = library
        .replace_pack(
            &s.incoming,
            &s.roots,
            |_: &Path| panic!("nothing to trash"),
            |_| {},
        )
        .unwrap();
    assert_eq!(pack.id, "mine");
    assert!(library.pack("mine").is_some());
}

#[test]
fn a_built_in_pack_is_never_replaced() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "core");
    let err = library
        .replace_pack(
            &s.incoming,
            &s.roots,
            |_: &Path| panic!("never trashed"),
            |_| {},
        )
        .unwrap_err();
    assert!(
        matches!(err, InstallError::BuiltIn(ref id) if id == "core"),
        "{err}"
    );
    assert!(library.pack("core").unwrap().is_built_in());
}

#[test]
fn when_the_old_pack_cannot_be_trashed_nothing_changes() {
    let (s, mut library) = setup();
    write_pack(&s.incoming, "mine");
    library.install_pack(&s.incoming, &s.roots, |_| {}).unwrap();
    let err = library
        .replace_pack(
            &s.incoming,
            &s.roots,
            |_: &Path| Err("no Trash".into()),
            |_| {},
        )
        .unwrap_err();
    assert!(matches!(err, InstallError::Trash(_)), "{err}");
    let user = s.roots.user.clone().unwrap();
    assert!(library.pack("mine").is_some());
    let names: Vec<_> = std::fs::read_dir(&user)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["mine"], "the staging copy is removed");
}
