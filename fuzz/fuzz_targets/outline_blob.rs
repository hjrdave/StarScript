//! Decodes arbitrary bytes as the outline blob of a Landmass or Lake.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = ssmap_core::file::decode_outline_blob(data);
});
