use std::env;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[path = "source_size.rs"]
mod source_size;

const DOCUMENT_STATUSES: [&str; 5] = [
    "active",
    "historical",
    "implemented",
    "normative",
    "superseded",
];

#[derive(Debug)]
enum BuildError {
    MissingManifestDirectory,
    MissingOutputDirectory,
    Io(io::Error),
    Path(std::path::StripPrefixError),
    Violations(Vec<String>),
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingManifestDirectory => {
                formatter.write_str("Cargo did not provide CARGO_MANIFEST_DIR")
            }
            Self::MissingOutputDirectory => formatter.write_str("Cargo did not provide OUT_DIR"),
            Self::Io(error) => write!(formatter, "structure check I/O failed: {error}"),
            Self::Path(error) => write!(formatter, "workspace path resolution failed: {error}"),
            Self::Violations(violations) => formatter.write_str(&violations.join("\n")),
        }
    }
}

impl Error for BuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Path(error) => Some(error),
            Self::MissingManifestDirectory | Self::MissingOutputDirectory | Self::Violations(_) => {
                None
            }
        }
    }
}

impl From<io::Error> for BuildError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<std::path::StripPrefixError> for BuildError {
    fn from(error: std::path::StripPrefixError) -> Self {
        Self::Path(error)
    }
}

fn main() -> Result<(), BuildError> {
    let manifest = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").ok_or(BuildError::MissingManifestDirectory)?,
    );
    let workspace = manifest.join("../..").canonicalize()?;
    let output = PathBuf::from(env::var_os("OUT_DIR").ok_or(BuildError::MissingOutputDirectory)?);
    let crates = workspace.join("crates");
    let design = workspace.join("design");
    // Watched paths are named relative to the package, the form Cargo itself stores.
    // An absolute path pins the recorded output to this checkout's location, so a
    // copied or snapshotted target directory would rerun every dependent crate.
    // Here it would be worse than a rebuild: the canonical path lies outside the package,
    // so a copied target would keep watching the checkout it was copied from.
    println!("cargo:rerun-if-changed=../../crates");
    println!("cargo:rerun-if-changed=../../design");

    let mut violations = Vec::new();
    let mut sizes = source_size::AuditCache::open(output.join("source-sizes"));
    inspect_tree(&crates, &workspace, &mut sizes, &mut violations)?;
    sizes.save()?;
    inspect_document_tree(&design, &workspace, &mut violations)?;
    if violations.is_empty() {
        return Ok(());
    }
    violations.sort();
    Err(BuildError::Violations(violations))
}

fn inspect_tree(
    directory: &Path,
    workspace: &Path,
    sizes: &mut source_size::AuditCache,
    violations: &mut Vec<String>,
) -> Result<(), BuildError> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            inspect_tree(&path, workspace, sizes, violations)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            inspect_file(&path, workspace, sizes, violations)?;
        }
    }
    Ok(())
}

fn inspect_file(
    path: &Path,
    workspace: &Path,
    sizes: &mut source_size::AuditCache,
    violations: &mut Vec<String>,
) -> Result<(), BuildError> {
    let source = fs::read_to_string(path)?;
    let relative = path.strip_prefix(workspace)?;
    sizes.inspect(&source, relative, violations);
    inspect_error_policy(&source, &relative.display().to_string(), violations);

    Ok(())
}

fn inspect_document_tree(
    directory: &Path,
    workspace: &Path,
    violations: &mut Vec<String>,
) -> Result<(), BuildError> {
    let mut entries = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            inspect_document_tree(&path, workspace, violations)?;
        } else if path.extension().and_then(|value| value.to_str()) == Some("md") {
            inspect_document(&path, workspace, violations)?;
        }
    }
    Ok(())
}

fn inspect_document(
    path: &Path,
    workspace: &Path,
    violations: &mut Vec<String>,
) -> Result<(), BuildError> {
    let source = fs::read_to_string(path)?;
    let relative = path.strip_prefix(workspace)?.display().to_string();
    let status = source
        .lines()
        .take(8)
        .find_map(|line| line.strip_prefix("Status: "));
    match status {
        Some(value) if supported_document_status(value) => {}
        Some(value) => {
            violations.push(format!("{relative}: unsupported document status {value:?}"));
        }
        None => violations.push(format!("{relative}: missing document lifecycle status")),
    }
    inspect_document_links(path, workspace, &source, violations);
    Ok(())
}

fn supported_document_status(value: &str) -> bool {
    if DOCUMENT_STATUSES.contains(&value) {
        return true;
    }
    let Some(link) = value.strip_prefix("superseded by [") else {
        return false;
    };
    let Some((label, target)) = link.split_once("](") else {
        return false;
    };
    !label.is_empty()
        && target
            .strip_suffix(')')
            .is_some_and(|target| !target.is_empty() && !target.contains(')'))
}

fn inspect_document_links(
    path: &Path,
    workspace: &Path,
    source: &str,
    violations: &mut Vec<String>,
) {
    for (line_index, line) in source.lines().enumerate() {
        let mut rest = line;
        while let Some(start) = rest.find("](") {
            rest = &rest[start + 2..];
            let Some(end) = rest.find(')') else {
                break;
            };
            let target = rest[..end].trim_matches(['<', '>']);
            rest = &rest[end + 1..];
            if target.is_empty()
                || target.starts_with('#')
                || target.contains("://")
                || target.starts_with("mailto:")
            {
                continue;
            }
            let local = target.split('#').next().unwrap_or_default();
            if local.is_empty() {
                continue;
            }
            let resolved = path.parent().unwrap_or(workspace).join(local);
            if !resolved.exists() {
                let relative = path.strip_prefix(workspace).unwrap_or(path).display();
                violations.push(format!(
                    "{relative}:{}: broken local link {target:?}",
                    line_index + 1
                ));
            }
        }
    }
}

fn inspect_error_policy(source: &str, relative: &str, violations: &mut Vec<String>) {
    for (line_index, line) in source.lines().enumerate() {
        let compact = line
            .chars()
            .filter(|value| !value.is_whitespace())
            .collect::<String>();
        let renders_error = compact.contains(concat!("error.", "to_string()"))
            || compact.contains(concat!("err.", "to_string()"))
            || compact.contains("format!(\"{}\",error)")
            || compact.contains("format!(\"{}\",err)");
        let branches_on_text = compact.contains(".contains(")
            || compact.contains(".starts_with(")
            || compact.contains(".ends_with(")
            || compact.contains("==")
            || compact.contains("!=")
            || compact.starts_with("match");
        if renders_error && branches_on_text {
            violations.push(format!(
                "{relative}:{}: error control flow must use a type or stable code",
                line_index + 1
            ));
        }
    }
    inspect_public_results(source, relative, violations);
}

fn inspect_public_results(source: &str, relative: &str, violations: &mut Vec<String>) {
    let lines = source.lines().collect::<Vec<_>>();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim_start();
        if !trimmed.starts_with("pub fn ") && !trimmed.starts_with("pub async fn ") {
            index += 1;
            continue;
        }
        let start = index;
        let mut signature = String::new();
        while index < lines.len() {
            signature.push_str(lines[index].trim());
            if lines[index].contains('{') || lines[index].trim_end().ends_with(';') {
                break;
            }
            index += 1;
        }
        if result_error_type(&signature).is_some_and(is_string_error) {
            violations.push(format!(
                "{relative}:{}: public Result must use a typed error",
                start + 1
            ));
        }
        index += 1;
    }
}

fn result_error_type(signature: &str) -> Option<&str> {
    let result = signature.find("Result<")? + "Result<".len();
    let value = &signature[result..];
    let mut depth = 0_u32;
    let mut comma = None;
    for (index, byte) in value.bytes().enumerate() {
        match byte {
            b'<' | b'(' | b'[' => depth += 1,
            b'>' if depth == 0 => return comma.map(|start| value[start..index].trim()),
            b'>' | b')' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => comma = Some(index + 1),
            _ => {}
        }
    }
    None
}

fn is_string_error(value: &str) -> bool {
    matches!(value, "String" | "&str" | "&'staticstr" | "&'static str")
}
