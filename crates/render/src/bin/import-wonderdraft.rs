//! Imports a Wonderdraft asset pack as an Asset pack and generates its Silhouettes (issue 602).
//!
//! ```text
//! cargo run -p starscript-render --bin import-wonderdraft -- <wonderdraft-pack> <new-pack-folder>
//!     [--size PX] [--gap PX] [--no-silhouettes]
//! ```
//!
//! `<wonderdraft-pack>` is the pack folder (the one holding `sprites`) or a folder holding
//! exactly one, such as an unzipped `assets/`. `<new-pack-folder>` must not exist yet, or be
//! empty. The import is [`starscript_core::asset::plan_import`]; the Silhouettes are made as the
//! `silhouettes` tool makes them, with the same `--size` and `--gap`.
//!
//! Wonderdraft packs carry no licence, so the new `pack.toml` says `TODO` for its licence and
//! author. The tool prints that, and everything else it could not carry over, as warnings.
//! Check the pack's licence before using or sharing it: many may only be used in Wonderdraft.

use std::path::PathBuf;
use std::process::ExitCode;

use starscript_core::asset::plan_import;
use starscript_render::pack_silhouettes::{self, Options};

const USAGE: &str = "usage: import-wonderdraft <wonderdraft-pack> <new-pack-folder> \
                     [--size PX] [--gap PX] [--no-silhouettes]";

struct Args {
    src: PathBuf,
    dest: PathBuf,
    options: Options,
    silhouettes: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = std::env::args().skip(1);
    let mut folders = Vec::new();
    let mut options = Options::default();
    let mut silhouettes = true;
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
            "--no-silhouettes" => silhouettes = false,
            "-h" | "--help" => return Err(USAGE.into()),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}\n{USAGE}")),
            _ => folders.push(PathBuf::from(arg)),
        }
    }
    let [src, dest] = <[PathBuf; 2]>::try_from(folders).map_err(|_| USAGE.to_owned())?;
    Ok(Args {
        src,
        dest,
        options,
        silhouettes,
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
    let import = plan_import(&args.src).map_err(|err| err.to_string())?;
    import.write(&args.dest).map_err(|err| err.to_string())?;
    println!(
        "imported `{}` as pack `{}` with {} Assets into {}",
        import.name,
        import.pack_id,
        import.files.len(),
        args.dest.display()
    );
    if args.silhouettes {
        pack_silhouettes::generate_for_pack(&args.dest, args.options, |id, outcome| {
            println!("{id}: {outcome}");
        })
        .map_err(|err| {
            format!(
                "{err}\nThe pack was written, but its Silhouettes are not finished. Run \
                 `cargo run -p starscript-render --bin silhouettes -- {}` to finish them.",
                args.dest.display()
            )
        })?;
    }
    for warning in &import.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}
