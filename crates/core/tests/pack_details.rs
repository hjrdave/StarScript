//! Editing an installed user pack's license, author and credits (issue 871).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests and benches may panic on failure"
)]

use std::path::{Path, PathBuf};

use starscript_core::asset::{
    EditError, PackDetails, PackLibrary, PackRoots, PackSource, TODO_LICENSE, read_pack,
};

/// A Wonderdraft-style manifest: a comment header, the "TODO" placeholders, other `[pack]`
/// fields and two Assets, one with its own author.
fn manifest(id: &str) -> String {
    format!(
        "# Imported from the Wonderdraft pack \"Hills\". Fill in `license`, `author` and \
         `credits` before using it.\n\n\
         [pack]\n\
         id = \"{id}\"\n\
         name = \"Hills\"\n\
         license = \"{TODO_LICENSE}\"\n\
         credits = \"TODO: who made Hills, from the Wonderdraft pack.\"\n\
         author = \"{TODO_LICENSE}\"  # fill this in\n\
         modified = \"2026-01-01\"\n\n\
         [[asset]]\n\
         id = \"one\"\n\
         name = \"One\"\n\
         category = \"hills\"\n\
         file = \"art/one.svg\"\n\
         anchor = [0.5, 1.0]\n\
         width = 8\n\n\
         # The second keeps its own author.\n\
         [[asset]]\n\
         id = \"two\"\n\
         name = \"Two\"\n\
         category = \"hills\"\n\
         file = \"art/two.svg\"\n\
         anchor = [0.5, 1.0]\n\
         width = 8\n\
         author = \"Someone else\"\n"
    )
}

fn write_pack(dir: &Path, id: &str) {
    std::fs::create_dir_all(dir.join("art")).unwrap();
    std::fs::write(dir.join("pack.toml"), manifest(id)).unwrap();
    std::fs::write(dir.join("art/one.svg"), "<svg/>").unwrap();
    std::fs::write(dir.join("art/two.svg"), "<svg/>").unwrap();
}

struct Setup {
    _tmp: tempfile::TempDir,
    roots: PackRoots,
}

impl Setup {
    fn manifest_of(&self, id: &str) -> PathBuf {
        let root = if id == "core" {
            self.roots.built_in.clone()
        } else {
            self.roots.user.clone().unwrap()
        };
        root.join(id).join("pack.toml")
    }
}

/// A built-in pack `core`, then two user packs `hills` and `vale`.
fn setup() -> (Setup, PackLibrary) {
    let tmp = tempfile::tempdir().unwrap();
    let built_in = tmp.path().join("builtin");
    let user = tmp.path().join("user");
    write_pack(&built_in.join("core"), "core");
    write_pack(&user.join("hills"), "hills");
    write_pack(&user.join("vale"), "vale");
    let roots = PackRoots {
        built_in,
        user: Some(user),
    };
    let (library, problems) = PackLibrary::load(&roots);
    assert_eq!(problems, []);
    (Setup { _tmp: tmp, roots }, library)
}

fn details(license: &str, author: &str, credits: &str) -> PackDetails {
    PackDetails {
        license: license.into(),
        author: author.into(),
        credits: credits.into(),
    }
}

fn ids(library: &PackLibrary) -> Vec<String> {
    library.packs().iter().map(|pack| pack.id.clone()).collect()
}

#[test]
fn an_import_s_placeholders_need_filling_in() {
    let (_, library) = setup();
    let hills = library.pack("hills").unwrap();
    assert!(hills.needs_details());
    assert_eq!(
        hills.details(),
        details(
            TODO_LICENSE,
            TODO_LICENSE,
            "TODO: who made Hills, from the Wonderdraft pack."
        )
    );
}

#[test]
fn editing_rewrites_only_the_three_fields_and_the_pack_still_loads() {
    let (s, mut library) = setup();
    let order = ids(&library);
    let edited = library
        .edit_pack_details(
            "hills",
            &details("  CC-BY-4.0 ", "Ada", "Art by Ada (ada.example)."),
            &s.roots,
        )
        .unwrap();

    // Everything else in the file is as it was: the header, the comments, the order.
    let file = std::fs::read_to_string(s.manifest_of("hills")).unwrap();
    let expected = manifest("hills")
        .replace(
            &format!("license = \"{TODO_LICENSE}\""),
            "license = \"CC-BY-4.0\"",
        )
        .replace(
            "credits = \"TODO: who made Hills, from the Wonderdraft pack.\"",
            "credits = \"Art by Ada (ada.example).\"",
        )
        .replace(
            &format!("author = \"{TODO_LICENSE}\"  # fill this in"),
            "author = \"Ada\"  # fill this in",
        );
    assert_eq!(file, expected);

    // The pack loads from disk with the new values, and the library has it in the same place.
    let reread = read_pack(
        &s.roots.user.clone().unwrap().join("hills"),
        PackSource::User,
    )
    .unwrap();
    assert_eq!(reread, edited);
    assert_eq!(library.pack("hills"), Some(&edited));
    assert_eq!(ids(&library), order);
    assert_eq!(edited.license, "CC-BY-4.0");
    assert_eq!(edited.author.as_deref(), Some("Ada"));
    assert!(!edited.needs_details());
    // Assets take the new pack author and license, unless they have their own author.
    assert_eq!(edited.asset("one").unwrap().author, "Ada");
    assert_eq!(edited.asset("one").unwrap().license, "CC-BY-4.0");
    assert_eq!(edited.asset("two").unwrap().author, "Someone else");
    // The other user pack is untouched.
    assert!(library.pack("vale").unwrap().needs_details());
}

#[test]
fn an_empty_author_is_left_out_when_every_asset_can_do_without() {
    let (s, mut library) = setup();
    // With an Asset relying on the pack's author, an empty one would not load.
    let err = library
        .edit_pack_details("hills", &details("CC0-1.0", " ", "Credits"), &s.roots)
        .unwrap_err();
    assert!(matches!(err, EditError::Invalid(_)), "{err}");
    assert_eq!(
        std::fs::read_to_string(s.manifest_of("hills")).unwrap(),
        manifest("hills")
    );

    // Once that Asset has its own, the pack's author can go.
    let path = s.manifest_of("hills");
    let text = std::fs::read_to_string(&path)
        .unwrap()
        .replace("width = 8\n\n#", "width = 8\nauthor = \"Bo\"\n\n#");
    std::fs::write(&path, text).unwrap();
    let (mut library, problems) = PackLibrary::load(&s.roots);
    assert_eq!(problems, []);
    let edited = library
        .edit_pack_details("hills", &details("CC0-1.0", "", "Credits"), &s.roots)
        .unwrap();
    assert_eq!(edited.author, None);
    let file = std::fs::read_to_string(&path).unwrap();
    assert!(!file.contains("fill this in"), "{file}");
    assert!(file.contains("author = \"Bo\""));
}

#[test]
fn an_empty_license_or_credits_is_refused_and_the_file_is_unchanged() {
    let (s, mut library) = setup();
    for bad in [
        details("", "Ada", "Credits"),
        details("CC0-1.0", "Ada", "  "),
    ] {
        let err = library
            .edit_pack_details("hills", &bad, &s.roots)
            .unwrap_err();
        assert!(matches!(&err, EditError::Invalid(_)), "{err}");
        assert!(err.to_string().contains("must not be empty"), "{err}");
    }
    assert_eq!(
        std::fs::read_to_string(s.manifest_of("hills")).unwrap(),
        manifest("hills")
    );
    assert!(library.pack("hills").unwrap().needs_details());
}

#[test]
fn a_built_in_pack_is_never_edited() {
    let (s, mut library) = setup();
    let err = library
        .edit_pack_details("core", &details("MIT", "Ada", "Credits"), &s.roots)
        .unwrap_err();
    assert!(matches!(&err, EditError::BuiltIn(id) if id == "core"));
    assert_eq!(
        std::fs::read_to_string(s.manifest_of("core")).unwrap(),
        manifest("core")
    );
    assert!(library.pack("core").unwrap().needs_details());
}

#[test]
fn an_unknown_pack_is_not_found() {
    let (s, mut library) = setup();
    let err = library
        .edit_pack_details("nope", &details("MIT", "Ada", "Credits"), &s.roots)
        .unwrap_err();
    assert!(matches!(&err, EditError::NotFound(id) if id == "nope"));
}
