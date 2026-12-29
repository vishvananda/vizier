//! Compile cardpack evidence and artifacts with Oracle Grammar.

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs,
    iter::Peekable,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    thread,
};
use vizier_content_magic::content_parts::{
    produce_release, release_files, write_release_directory,
};
use vizier_content_magic_compiler::{
    CardCoverage, CardPackCompileError, CardSource, CompiledCard, CoverageReport, EvidenceManifest,
    IdLedger, LoadedCardPack, OracleGrammarCompiler, OracleGrammarSnapshot, default_ruleset,
    draft_evidence, load_cardpack,
};
use vizier_rules::Ruleset;

use super::{
    ToolError, create_parent, format_hash, path_argument, print_audit, read_source, require_end,
    source_evidence, write_evidence,
};

/// The ID ledger of a release directory that the repository keeps.
pub(super) const LEDGER_FILE: &str = "ledger.txt";

fn published_snapshot(source: &str, archive: &Path) -> Result<OracleGrammarSnapshot, ToolError> {
    let ids = source_ids(source).collect::<Result<_, _>>()?;
    OracleGrammarSnapshot::load(archive, &ids)
        .map_err(|error| ToolError::OracleGrammar(error.to_string()))
}

enum Frontend {
    Live(Box<OracleGrammarCompiler>),
    Published(OracleGrammarSnapshot),
}

impl Frontend {
    fn load(source: &str, published_faces: Option<&Path>) -> Result<Self, ToolError> {
        if let Some(path) = published_faces {
            return Ok(Self::Published(published_snapshot(source, path)?));
        }
        let compiler = OracleGrammarCompiler::load()
            .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
        Ok(Self::Live(Box::new(compiler)))
    }

    fn compile(&self, line: &str, ruleset: &Ruleset) -> Result<CompiledCard, Box<CardCoverage>> {
        match self {
            Self::Live(compiler) => compiler.compile_json_line(line, ruleset),
            Self::Published(snapshot) => snapshot.compile_json_line(line, ruleset),
        }
    }

    /// Links the release that keeps the IDs of the ledger.
    fn link(
        &self,
        source: &str,
        evidence: &EvidenceManifest,
        ledger: &mut IdLedger,
    ) -> Result<LoadedCardPack, CardPackCompileError> {
        match self {
            Self::Live(compiler) => compiler.link_ledger_release(source, evidence, ledger),
            Self::Published(snapshot) => snapshot.link_ledger_release(source, evidence, ledger),
        }
    }

    fn link_with_jobs(
        &self,
        source: &str,
        evidence: &EvidenceManifest,
        ledger: &mut IdLedger,
        jobs: Option<NonZeroUsize>,
    ) -> Result<LoadedCardPack, ToolError> {
        match (jobs, self) {
            (Some(jobs), Self::Published(snapshot)) => {
                Ok(snapshot.link_ledger_release_ordered(source, evidence, ledger, jobs)?)
            }
            (None, _) => Ok(self.link(source, evidence, ledger)?),
            (Some(_), Self::Live(_)) => Err(ToolError::Usage),
        }
    }
}

// Ordered jobs are opt-in and restricted to the published single-source paths.
fn ordered_jobs(
    command: &str,
    published: bool,
    arguments: &mut Peekable<impl Iterator<Item = OsString>>,
) -> Result<Option<NonZeroUsize>, ToolError> {
    if arguments.peek().is_none_or(|arg| arg != "--jobs") {
        return Ok(None);
    }
    if !published || !matches!(command, "evidence" | "verify" | "release-write") {
        return Err(ToolError::Usage);
    }
    arguments.next();
    let requested = arguments
        .next()
        .and_then(|value| value.to_str()?.parse::<NonZeroUsize>().ok())
        .ok_or(ToolError::Usage)?;
    let available = thread::available_parallelism().unwrap_or(NonZeroUsize::MIN);
    Ok(Some(cap_ordered_jobs(requested, available)))
}

fn cap_ordered_jobs(requested: NonZeroUsize, available: NonZeroUsize) -> NonZeroUsize {
    requested
        .min(available)
        .min(NonZeroUsize::new(4).expect("four is nonzero"))
}

pub(super) fn command(
    command: &str,
    arguments: &mut Peekable<impl Iterator<Item = OsString>>,
) -> Result<(), ToolError> {
    let published_faces = if arguments
        .peek()
        .is_some_and(|arg| arg == "--published-faces")
    {
        arguments.next();
        Some(path_argument(arguments.next())?)
    } else {
        None
    };
    if matches!(command, "refresh-set" | "refresh-sets") {
        let archive = published_faces.ok_or(ToolError::Usage)?;
        return super::refresh::published_command(arguments, command == "refresh-sets", &archive);
    }
    if command == "build-packs" {
        let archive = published_faces.ok_or(ToolError::Usage)?;
        return build_packs(arguments, &archive);
    }
    if command == "catalog-identity" {
        let archive = published_faces.ok_or(ToolError::Usage)?;
        return super::catalog_identity::command(arguments, &archive);
    }
    if command == "class-coverage" && published_faces.is_none() {
        return super::class_coverage::command(arguments);
    }
    if command == "audit" && published_faces.is_none() {
        let source = read_source(&path_argument(arguments.next())?)?;
        require_end(arguments)?;
        let compiler = OracleGrammarCompiler::load()
            .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
        let ruleset = default_ruleset()?;
        let report =
            CoverageReport::from_cards(source.lines().filter(|line| !line.trim().is_empty()).map(
                |line| {
                    compiler
                        .compile_json_line(line, &ruleset)
                        .map_or_else(|coverage| *coverage, |card| card.coverage)
                },
            ));
        print_audit(&report, OracleGrammarCompiler::compiler_hash().0);
        return Ok(());
    }
    if command == "compiler-hash" && published_faces.is_none() {
        require_end(arguments)?;
        println!("{}", format_hash(OracleGrammarCompiler::compiler_hash().0));
        return Ok(());
    }
    if command == "release-write" {
        return release_write(arguments, published_faces.as_deref());
    }
    if !matches!(command, "evidence" | "build" | "verify") {
        return Err(ToolError::Usage);
    }
    let jobs = ordered_jobs(command, published_faces.is_some(), arguments)?;
    let source = path_argument(arguments.next())?;
    let evidence = path_argument(arguments.next())?;
    let artifact = if command == "evidence" {
        None
    } else {
        Some(path_argument(arguments.next())?)
    };
    require_end(arguments)?;
    if jobs.is_some() && artifact.as_ref().is_some_and(|path| !path.is_dir()) {
        return Err(ToolError::Usage);
    }

    let source = fs::read_to_string(source)?;
    let frontend = Frontend::load(&source, published_faces.as_deref())?;
    let Some(artifact) = artifact else {
        return match (jobs, &frontend) {
            (Some(jobs), Frontend::Published(snapshot)) => {
                let cards = snapshot.compile_source_ordered(&source, &default_ruleset()?, jobs)?;
                let manifest = draft_evidence(&cards)?;
                create_parent(&evidence)?;
                fs::write(evidence, manifest.to_text())?;
                Ok(())
            }
            (None, _) => write_evidence(&source, &evidence, |line, ruleset| {
                frontend.compile(line, ruleset)
            })
            .map(drop),
            (Some(_), Frontend::Live(_)) => Err(ToolError::Usage),
        };
    };
    let evidence = EvidenceManifest::from_text(&fs::read_to_string(evidence)?)?;
    if command == "verify" && artifact.is_dir() {
        return verify_release(&source, &evidence, &artifact, &frontend, jobs);
    }
    // A directory removed after argument validation must not fall back to
    // artifact verification when ordered jobs were requested.
    if jobs.is_some() {
        return Err(ToolError::Usage);
    }
    let expected = match frontend {
        Frontend::Live(compiler) => compiler.compile_cardpack_artifact(&source, &evidence)?,
        Frontend::Published(snapshot) => snapshot.compile_cardpack_artifact(&source, &evidence)?,
    };
    if command == "verify" {
        let actual = fs::read(artifact)?;
        if actual != expected {
            return Err(ToolError::ArtifactOutOfDate);
        }
        load_cardpack(&actual)?;
    } else {
        create_parent(&artifact)?;
        fs::write(artifact, expected)?;
    }
    Ok(())
}

/// Links the release that keeps the ledger's IDs, writes its directory and
/// then the ledger with the new IDs. The ledger file must exist, except with
/// `--first-release`, which starts it. Prints the release root.
fn release_write(
    arguments: &mut Peekable<impl Iterator<Item = OsString>>,
    published_faces: Option<&Path>,
) -> Result<(), ToolError> {
    let jobs = ordered_jobs("release-write", published_faces.is_some(), arguments)?;
    let first_release = arguments.peek().is_some_and(|arg| arg == "--first-release");
    if first_release {
        arguments.next();
    }
    let source = path_argument(arguments.next())?;
    let evidence = path_argument(arguments.next())?;
    let ledger_path = path_argument(arguments.next())?;
    let directory = path_argument(arguments.next())?;
    require_end(arguments)?;

    let mut ledger = IdLedger::read(&ledger_path, first_release)?;
    let source = fs::read_to_string(source)?;
    let evidence = EvidenceManifest::from_text(&fs::read_to_string(evidence)?)?;
    let linked = Frontend::load(&source, published_faces)?.link_with_jobs(
        &source,
        &evidence,
        &mut ledger,
        jobs,
    )?;
    let release = produce_release(&linked)?;
    write_release_directory(&release, &directory)?;
    create_parent(&ledger_path)?;
    fs::write(ledger_path, ledger.to_text())?;
    println!("{}", format_hash(release.root.0.0));
    Ok(())
}

/// Links the source with the ledger of the directory and compares each file
/// of that release with the file in the directory. A link that needs a new ID
/// is out of date.
fn verify_release(
    source: &str,
    evidence: &EvidenceManifest,
    directory: &Path,
    frontend: &Frontend,
    jobs: Option<NonZeroUsize>,
) -> Result<(), ToolError> {
    let ledger = IdLedger::read(&directory.join(LEDGER_FILE), false)?;
    let mut linked_ledger = ledger.clone();
    let linked = frontend.link_with_jobs(source, evidence, &mut linked_ledger, jobs)?;
    if linked_ledger != ledger {
        return Err(ToolError::ArtifactOutOfDate);
    }
    for (name, expected) in release_files(&produce_release(&linked)?)? {
        if fs::read(directory.join(name))? != expected {
            return Err(ToolError::ArtifactOutOfDate);
        }
    }
    Ok(())
}

fn source_ids(source: &str) -> impl Iterator<Item = Result<String, serde_json::Error>> {
    source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<CardSource>(line).map(|card| card.oracle_id))
}

pub(super) fn draft_published_artifact(
    source: &str,
    evidence_path: &Path,
    archive: &Path,
) -> Result<Vec<u8>, ToolError> {
    draft_artifact(source, evidence_path, &published_snapshot(source, archive)?)
}

/// The release of a source that keeps the IDs of the ledger.
pub(super) fn draft_published_release(
    source: &str,
    evidence_path: &Path,
    archive: &Path,
    ledger: &mut IdLedger,
) -> Result<LoadedCardPack, ToolError> {
    let snapshot = published_snapshot(source, archive)?;
    let evidence = write_evidence(source, evidence_path, |line, ruleset| {
        snapshot.compile_json_line(line, ruleset)
    })?;
    Ok(snapshot.link_ledger_release(source, &evidence, ledger)?)
}

fn draft_artifact(
    source: &str,
    evidence_path: &Path,
    snapshot: &OracleGrammarSnapshot,
) -> Result<Vec<u8>, ToolError> {
    let evidence = write_evidence(source, evidence_path, |line, ruleset| {
        snapshot.compile_json_line(line, ruleset)
    })?;
    Ok(snapshot.compile_cardpack_artifact(source, &evidence)?)
}

struct PackBuild {
    source_path: PathBuf,
    source: String,
    evidence: PathBuf,
    artifact: PathBuf,
}

impl PackBuild {
    fn compile(&self, snapshot: &OracleGrammarSnapshot) -> Result<(String, Vec<u8>), ToolError> {
        let evidence = source_evidence(&self.source, |line, ruleset| {
            snapshot.compile_json_line(line, ruleset)
        })?;
        let artifact = snapshot.compile_cardpack_artifact(&self.source, &evidence)?;
        Ok((evidence.to_text(), artifact))
    }

    fn publish(&self, output: Result<(String, Vec<u8>), ToolError>) -> Result<(), ToolError> {
        let result = (|| {
            let (evidence, artifact) = output?;
            create_parent(&self.evidence)?;
            fs::write(&self.evidence, evidence)?;
            create_parent(&self.artifact)?;
            fs::write(&self.artifact, artifact)?;
            Ok::<_, ToolError>(())
        })();
        result.map_err(|error| {
            ToolError::OracleGrammar(format!("{}: {error}", self.source_path.display()))
        })
    }
}

fn build_packs(
    arguments: &mut Peekable<impl Iterator<Item = OsString>>,
    archive: &Path,
) -> Result<(), ToolError> {
    let jobs = if arguments.peek().is_some_and(|flag| flag == "--jobs") {
        arguments.next();
        arguments
            .next()
            .and_then(|value| value.to_str()?.parse::<NonZeroUsize>().ok())
            .ok_or(ToolError::Usage)?
    } else {
        NonZeroUsize::MIN
    };
    let jobs = jobs.min(thread::available_parallelism().unwrap_or(NonZeroUsize::MIN));
    let mut packs = Vec::new();
    let mut ids = BTreeSet::new();
    while let Some(source) = arguments.next() {
        let source_path = path_argument(Some(source))?;
        let evidence = path_argument(arguments.next())?;
        let artifact = path_argument(arguments.next())?;
        let source = fs::read_to_string(&source_path)?;
        for id in source_ids(&source) {
            ids.insert(id?);
        }
        packs.push(PackBuild {
            source_path,
            source,
            evidence,
            artifact,
        });
    }
    if packs.is_empty() {
        return Err(ToolError::Usage);
    }
    let snapshot = OracleGrammarSnapshot::load(archive, &ids)
        .map_err(|error| ToolError::OracleGrammar(error.to_string()))?;
    for batch in packs.chunks(jobs.get()) {
        if let [pack] = batch {
            pack.publish(pack.compile(&snapshot))?;
            continue;
        }
        // Only the CPU work runs in parallel. Writes and reported errors keep
        // argument order, including callers sharing output paths.
        thread::scope(|scope| {
            let workers = batch
                .iter()
                .map(|pack| super::card_worker().spawn_scoped(scope, || pack.compile(&snapshot)))
                .collect::<Result<Vec<_>, _>>()?;
            for (pack, worker) in batch.iter().zip(workers) {
                let output = worker.join().unwrap_or_else(|_| {
                    Err(ToolError::OracleGrammar("cardpack worker panicked".into()))
                });
                pack.publish(output)?;
            }
            Ok::<_, ToolError>(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod ordered_jobs_tests {
    use super::*;

    fn args(values: &[&str]) -> Peekable<std::vec::IntoIter<OsString>> {
        values
            .iter()
            .map(|value| OsString::from(*value))
            .collect::<Vec<_>>()
            .into_iter()
            .peekable()
    }

    #[test]
    fn omitted_jobs_preserves_serial_and_source_argument() {
        let mut arguments = args(&["source", "evidence"]);
        assert!(
            ordered_jobs("evidence", true, &mut arguments)
                .unwrap()
                .is_none()
        );
        assert_eq!(arguments.next(), Some(OsString::from("source")));
    }

    #[test]
    fn ordered_jobs_are_bounded_by_request_cpu_and_four() {
        let nz = |value| NonZeroUsize::new(value).unwrap();
        assert_eq!(cap_ordered_jobs(nz(2), nz(8)), nz(2));
        assert_eq!(cap_ordered_jobs(nz(8), nz(3)), nz(3));
        assert_eq!(cap_ordered_jobs(nz(8), nz(8)), nz(4));
        let mut arguments = args(&["--jobs", "4", "source"]);
        let jobs = ordered_jobs("verify", true, &mut arguments)
            .unwrap()
            .unwrap();
        assert!((1..=4).contains(&jobs.get()));
        assert_eq!(arguments.next(), Some(OsString::from("source")));
    }

    #[test]
    fn ordered_jobs_refuse_invalid_counts_and_unsupported_frontends() {
        for values in [&["--jobs"][..], &["--jobs", "0"], &["--jobs", "bad"]] {
            assert!(matches!(
                ordered_jobs("evidence", true, &mut args(values)),
                Err(ToolError::Usage)
            ));
        }
        for (command, published) in [("evidence", false), ("verify", false), ("build", true)] {
            assert!(matches!(
                ordered_jobs(command, published, &mut args(&["--jobs", "2"])),
                Err(ToolError::Usage)
            ));
        }
    }

    #[test]
    fn ordered_jobs_reject_duplicate_and_extra_arguments_before_io() {
        for values in [
            &[
                "--published-faces",
                "faces",
                "--jobs",
                "2",
                "--jobs",
                "3",
                "source",
                "evidence",
            ][..],
            &[
                "--published-faces",
                "faces",
                "--jobs",
                "2",
                "source",
                "evidence",
                "extra",
            ],
        ] {
            assert!(matches!(
                command("evidence", &mut args(values)),
                Err(ToolError::Usage)
            ));
        }
    }

    #[test]
    fn ordered_jobs_reject_non_numeric_and_missing_counts_before_io() {
        for values in [
            &["--published-faces", "faces", "--jobs"][..],
            &[
                "--published-faces",
                "faces",
                "--jobs",
                "-1",
                "source",
                "evidence",
            ],
            &[
                "--published-faces",
                "faces",
                "--jobs",
                "0",
                "source",
                "evidence",
            ],
        ] {
            assert!(matches!(
                command("evidence", &mut args(values)),
                Err(ToolError::Usage)
            ));
        }
    }

    #[test]
    fn release_jobs_are_opt_in_and_preserve_first_release_flag() {
        let mut serial = args(&["--first-release", "source"]);
        assert!(
            ordered_jobs("release-write", true, &mut serial)
                .unwrap()
                .is_none()
        );
        assert_eq!(serial.next(), Some(OsString::from("--first-release")));
        let mut parallel = args(&["--jobs", "2", "--first-release", "source"]);
        let jobs = ordered_jobs("release-write", true, &mut parallel)
            .unwrap()
            .unwrap();
        assert!((1..=2).contains(&jobs.get()));
        assert_eq!(parallel.next(), Some(OsString::from("--first-release")));
        assert!(matches!(
            ordered_jobs("release-write", false, &mut args(&["--jobs", "2"])),
            Err(ToolError::Usage)
        ));
        assert!(matches!(
            ordered_jobs("release-write", true, &mut args(&["--jobs", "0"])),
            Err(ToolError::Usage)
        ));
    }

    #[test]
    fn ordered_verify_refuses_a_file_target_before_loading_sources() {
        let executable = std::env::current_exe().unwrap();
        let mut arguments = vec![
            OsString::from("--published-faces"),
            OsString::from("faces"),
            OsString::from("--jobs"),
            OsString::from("2"),
            OsString::from("source"),
            OsString::from("evidence"),
            executable.into_os_string(),
        ]
        .into_iter()
        .peekable();
        assert!(matches!(
            command("verify", &mut arguments),
            Err(ToolError::Usage)
        ));
    }
}
