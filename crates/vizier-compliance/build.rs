use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn Error>> {
    let manifest_dir =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").ok_or("missing manifest directory")?);
    let repository_root = manifest_dir.join("../..");
    let cards_root = repository_root.join("fixtures/cards");
    let foundation_source = cards_root.join("foundation-candidates.jsonl");
    let mut sources = vec![cards_root.join("unlimited-candidates.jsonl")];
    let sets_root = cards_root.join("sets");
    if sets_root.is_dir() {
        let mut set_sources = fs::read_dir(&sets_root)?
            .map(|entry| entry.map(|entry| entry.path().join("candidates.jsonl")))
            .collect::<Result<Vec<_>, _>>()?;
        set_sources.retain(|path| path.is_file());
        set_sources.sort();
        sources.extend(set_sources);
    }
    // Watched paths are named relative to the package, the form Cargo itself stores.
    // An absolute path pins the recorded output to this checkout's location, so a
    // copied or snapshotted target directory would rerun every dependent crate.
    for watched in std::iter::once(&sets_root)
        .chain(&sources)
        .chain(std::iter::once(&foundation_source))
    {
        let watched = watched.strip_prefix(&manifest_dir).unwrap_or(watched);
        println!("cargo:rerun-if-changed={}", watched.display());
    }
    let mut output = concatenate(&sources)?;
    output.push_str(&fs::read_to_string(&foundation_source)?);
    if !output.ends_with('\n') {
        output.push('\n');
    }
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("missing output directory")?);
    fs::write(out_dir.join("card-set-candidates.jsonl"), output)?;
    Ok(())
}

fn concatenate(sources: &[PathBuf]) -> Result<String, Box<dyn Error>> {
    let mut output = String::new();
    for source in sources {
        let contents = fs::read_to_string(source)?;
        output.push_str(&contents);
        if !contents.ends_with('\n') {
            output.push('\n');
        }
    }
    Ok(output)
}
