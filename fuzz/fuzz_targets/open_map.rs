//! Opens arbitrary bytes as a Map file, as File > Open and the Home tab's previews do.
#![no_main]

use libfuzzer_sys::fuzz_target;
use starscript_core::file::{MapFile, read_canvas, read_preview};

fuzz_target!(|data: &[u8]| {
    let Ok(dir) = tempfile::tempdir() else { return };
    let path = dir.path().join("fuzz.ssmap");
    if std::fs::write(&path, data).is_err() {
        return;
    }
    // Each may fail with an error; none may panic, hang or run out of memory.
    let _ = read_canvas(&path);
    let _ = read_preview(&path);
    let _ = MapFile::open(&path);
});
