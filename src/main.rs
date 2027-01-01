mod audio;
#[cfg(target_os = "macos")]
mod desktop;
mod engine;
#[cfg(any(target_os = "macos", test))]
mod line_breaks;
mod models;
#[cfg(target_os = "macos")]
mod platform;
#[cfg(any(target_os = "macos", test))]
mod postprocess;
#[cfg(any(target_os = "macos", test))]
mod recording;
#[cfg(any(target_os = "macos", test))]
mod settings;

use anyhow::{Result, bail};
use std::{path::Path, sync::Arc};
fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let catalog = models::Catalog::load()?;
    let root = models::data_dir()?.join("models");
    match args.first().map(String::as_str) {
        Some("languages") if args.len() == 1 => {
            for (lang, name) in catalog.languages() {
                println!("{lang:20} {name}");
            }
        }
        Some("download") if args.len() == 2 => {
            catalog.install(&root, &args[1], None)?;
            println!("Language pack ready: {}", args[1]);
        }
        Some("import") if args.len() == 3 => {
            catalog.install(&root, &args[1], Some(Path::new(&args[2])))?;
            println!("Language pack ready: {}", args[1]);
        }
        Some("transcribe") if (2..=3).contains(&args.len()) => {
            let pcm = audio::read_wav(Path::new(&args[1]))?;
            let lang = args.get(2).map_or("en", String::as_str);
            let engine = engine::Engine::new(Arc::new(catalog), root);
            println!("{}", engine.transcribe(lang, &pcm)?);
        }
        Some("--version" | "-V") => println!("Local Dictation {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => print_help(),
        None => {
            #[cfg(target_os = "macos")]
            desktop::run(catalog, root)?;
            #[cfg(not(target_os = "macos"))]
            print_help();
        }
        _ => bail!("Unknown command; use --help"),
    }
    Ok(())
}
fn print_help() {
    println!(
        "Local Dictation\n  local-dictation                  Open macOS menu bar\n  local-dictation languages        List supported language codes\n  local-dictation download en      Install a verified pack\n  local-dictation import en DIR    Import verified local model files\n  local-dictation transcribe FILE.wav [LANG]  Transcribe locally"
    );
}
fn main() {
    if let Err(err) = run() {
        eprintln!("Local Dictation: {err:#}");
        std::process::exit(1);
    }
}
