//! Generates Silhouettes for an Asset pack's outline art (ADR 0003).
//!
//! ```text
//! cargo run -p starscript-render --bin silhouettes -- <pack-folder> [--size PX] [--gap PX] [--force]
//! ```
//!
//! For each Asset without a hand-authored Silhouette, rasterises its art with the longer side
//! `--size` pixels (default 512; PNG art keeps its own size), fills it inward from the outer
//! edge, writes `silhouettes/<asset-id>.png`, and sets the Asset's `silhouette` field in
//! `pack.toml`, keeping the rest of the file as written. A `silhouette` naming any other file
//! is hand-authored and left alone. Existing generated files are kept unless `--force` is given.
//! The work is done by [`starscript_render::pack_silhouettes`].

use std::path::PathBuf;
use std::process::ExitCode;

use starscript_core::asset::PACK_MANIFEST;
use starscript_render::pack_silhouettes::{self, Options};

const USAGE: &str = "usage: silhouettes <pack-folder> [--size PX] [--gap PX] [--force]";

struct Args {
    pack: PathBuf,
    options: Options,
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let mut pack = None;
    let mut options = Options::default();
    while let Some(arg) = args.next() {
        let mut number = |name: &str| -> Result<u32, String> {
            args.next()
                .and_then(|value| value.parse().ok())
                .filter(|value| *value > 0 || name == "--gap")
                .ok_or_else(|| format!("{name} needs a whole number of pixels"))
        };
        match arg.as_str() {
            "--size" => options.size = number("--size")?,
            "--gap" => options.gap = number("--gap")?,
            "--force" => options.force = true,
            "-h" | "--help" => return Err(USAGE.into()),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}\n{USAGE}")),
            _ if pack.is_none() => pack = Some(PathBuf::from(arg)),
            _ => return Err(USAGE.into()),
        }
    }
    Ok(Args {
        pack: pack.ok_or(USAGE)?,
        options,
    })
}

fn main() -> ExitCode {
    match parse_args().and_then(|args| run(&args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), String> {
    let edited = pack_silhouettes::generate_for_pack(&args.pack, args.options, |id, outcome| {
        println!("{id}: {outcome}");
    })
    .map_err(|err| err.to_string())?;
    if edited {
        println!("updated {}", args.pack.join(PACK_MANIFEST).display());
    }
    Ok(())
}
