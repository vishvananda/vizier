use std::collections::BTreeMap;
use std::env;
use std::error::Error;
use std::ffi::OsString;
use std::fmt;
use std::fs;
#[cfg(feature = "oracle-grammar")]
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::Serialize;

use vizier_content_magic::content_parts::{
    PartsError, check_release, load_pack, read_release_directory,
};
#[cfg(feature = "oracle-grammar")]
use vizier_content_magic_compiler::ScryfallSetImportError;
#[cfg(feature = "oracle-grammar")]
use vizier_content_magic_compiler::{
    CardCoverage, CoverageReport, EvidenceManifest, default_ruleset, draft_evidence,
};
use vizier_content_magic_compiler::{
    CardDeckRestriction, DefinitionCatalog, ManaKind, ManaSymbol, ReminderPolicy,
    RulesTextRenderer, TypeLine,
};

#[cfg(feature = "oracle-grammar")]
#[path = "cardpack/admission.rs"]
mod admission;
#[cfg(feature = "oracle-grammar")]
#[path = "cardpack/catalog_identity.rs"]
mod catalog_identity;
#[path = "cardpack/class_coverage.rs"]
#[cfg(feature = "oracle-grammar")]
mod class_coverage;
#[cfg(feature = "oracle-grammar")]
#[path = "cardpack/oracle_grammar.rs"]
mod oracle_grammar;
#[path = "cardpack/refresh.rs"]
#[cfg(feature = "oracle-grammar")]
mod refresh;
#[cfg(feature = "oracle-grammar")]
#[path = "cardpack/set_audit.rs"]
mod set_audit;

/// A thread that compiles cards, with the stack of a main thread. The compiler
/// recurses over nested nodes, and an unoptimized build has large frames.
fn card_worker() -> std::thread::Builder {
    const STACK_BYTES: usize = 8 << 20;
    std::thread::Builder::new().stack_size(STACK_BYTES)
}

fn main() -> ExitCode {
    match run(env::args_os().skip(1)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
fn run(arguments: impl Iterator<Item = OsString>) -> Result<(), ToolError> {
    let mut arguments = arguments.peekable();
    let command = arguments.next().ok_or(ToolError::Usage)?;
    if arguments.peek().is_some_and(|arg| arg == "--game") {
        arguments.next();
        let game = arguments.next().ok_or(ToolError::Usage)?;
        if !matches!(game.to_str(), Some("magic" | "mtg")) {
            return Err(ToolError::Usage);
        }
    }
    let command = command.to_str().ok_or(ToolError::Usage)?;
    if command == "manifest" {
        return manifest_command(&mut arguments);
    }
    if command == "release-check" {
        return release_check_command(&mut arguments);
    }
    #[cfg(feature = "oracle-grammar")]
    {
        if arguments
            .peek()
            .is_some_and(|arg| arg == "--oracle-grammar")
        {
            arguments.next();
        }
        oracle_grammar::command(command, &mut arguments)
    }
    #[cfg(not(feature = "oracle-grammar"))]
    Err(ToolError::OracleGrammarFeatureRequired)
}

/// Reads a release directory, checks each file against the descriptor and
/// admits the release that the files hold. Prints the release root.
fn release_check_command(arguments: &mut impl Iterator<Item = OsString>) -> Result<(), ToolError> {
    let directory = path_argument(arguments.next())?;
    require_end(arguments)?;
    let release = read_release_directory(&directory)?;
    check_release(&release)?;
    println!("{}", format_hash(release.root.0.0));
    Ok(())
}

#[derive(Serialize)]
struct BrowserCard {
    name: String,
    cost: String,
    #[serde(rename = "type")]
    type_line: String,
    rules_text: String,
    #[serde(skip_serializing_if = "is_false")]
    requires_ante: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    dungeon_oracle_id: Option<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "Serde skip_serializing_if passes the field by reference"
)]
fn is_false(value: &bool) -> bool {
    !*value
}

fn manifest_command(arguments: &mut impl Iterator<Item = OsString>) -> Result<(), ToolError> {
    let artifact = path_argument(arguments.next())?;
    let output = path_argument(arguments.next())?;
    require_end(arguments)?;
    let loaded = load_pack(&artifact)?;
    let renderer = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None);
    let mut cards = BTreeMap::new();
    for card in &loaded.catalog.cards {
        let face = loaded
            .catalog
            .faces
            .get(id_index(card.default_face)?)
            .ok_or(ToolError::ManifestReference)?;
        let report = renderer.render_card(card.id);
        if !report.is_complete() {
            return Err(ToolError::ManifestRulesText(format!(
                "card {} has {} rendering errors",
                card.id.index(),
                report.errors.len()
            )));
        }
        let rules_text = report
            .plain_text(&loaded.catalog)
            .map_err(|error| ToolError::ManifestRulesText(error.to_string()))?;
        let mut visible = browser_card(
            &loaded.catalog,
            face.name,
            face.mana_cost,
            &face.type_line,
            false,
            rules_text,
            card.deck_restrictions
                .contains(&CardDeckRestriction::RequiresAnte),
        )?;
        visible.dungeon_oracle_id = loaded
            .catalog
            .dungeons
            .contains_key(&card.id)
            .then(|| card.oracle_id.clone());
        cards.insert(i64::from(card.id.index()), visible);
    }
    for token in &loaded.catalog.tokens {
        cards.insert(
            -i64::from(token.id.index()) - 1,
            browser_card(
                &loaded.catalog,
                token.name,
                token.mana_cost,
                &token.type_line,
                true,
                String::new(),
                false,
            )?,
        );
    }
    create_parent(&output)?;
    fs::write(output, serde_json::to_string_pretty(&cards)? + "\n")?;
    Ok(())
}

fn browser_card(
    catalog: &DefinitionCatalog,
    name: vizier_content_magic_compiler::CardNameId,
    mana_cost: vizier_content_magic_compiler::CostExprId,
    type_line: &TypeLine,
    token: bool,
    rules_text: String,
    requires_ante: bool,
) -> Result<BrowserCard, ToolError> {
    let name = catalog
        .registries
        .card_names
        .get(name)
        .ok_or(ToolError::ManifestReference)?
        .external_id
        .clone();
    let cost = catalog
        .costs
        .get(id_index(mana_cost)?)
        .ok_or(ToolError::ManifestReference)?
        .symbols
        .iter()
        .map(mana_symbol)
        .collect::<String>();
    Ok(BrowserCard {
        name,
        cost,
        type_line: format_type_line(catalog, type_line, token)?,
        rules_text,
        requires_ante,
        dungeon_oracle_id: None,
    })
}

fn format_type_line(
    catalog: &DefinitionCatalog,
    line: &TypeLine,
    token: bool,
) -> Result<String, ToolError> {
    let mut types = if token {
        vec!["Token".to_owned()]
    } else {
        Vec::new()
    };
    types.extend(
        line.supertypes
            .iter()
            .map(|id| {
                catalog
                    .registries
                    .supertypes
                    .get(*id)
                    .map(|entry| entry.external_id.clone())
                    .ok_or(ToolError::ManifestReference)
            })
            .collect::<Result<Vec<_>, _>>()?,
    );
    types.extend(
        line.card_types
            .iter()
            .map(|id| {
                catalog
                    .registries
                    .card_types
                    .get(*id)
                    .map(|entry| entry.external_id.clone())
                    .ok_or(ToolError::ManifestReference)
            })
            .collect::<Result<Vec<_>, _>>()?,
    );
    let subtypes = line
        .subtypes
        .iter()
        .map(|id| {
            catalog
                .registries
                .subtypes
                .get(*id)
                .map(|entry| entry.external_id.clone())
                .ok_or(ToolError::ManifestReference)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(if subtypes.is_empty() {
        types.join(" ")
    } else {
        format!("{} — {}", types.join(" "), subtypes.join(" "))
    })
}

fn mana_symbol(symbol: &ManaSymbol) -> String {
    let kind = |kind| match kind {
        ManaKind::White => "W",
        ManaKind::Blue => "U",
        ManaKind::Black => "B",
        ManaKind::Red => "R",
        ManaKind::Green => "G",
        ManaKind::Colorless => "C",
    };
    match symbol {
        ManaSymbol::Generic(value) => value.to_string(),
        ManaSymbol::Kind(value) => kind(*value).to_owned(),
        ManaSymbol::Variable => "X".to_owned(),
        ManaSymbol::Snow => "S".to_owned(),
        ManaSymbol::Hybrid(left, right) => format!("{}/{}", kind(*left), kind(*right)),
        ManaSymbol::Phyrexian(value) => format!("{}/P", kind(*value)),
        ManaSymbol::GenericHybrid(value, kind_value) => format!("{value}/{}", kind(*kind_value)),
        ManaSymbol::PhyrexianHybrid(left, right) => {
            format!("{}/{}/P", kind(*left), kind(*right))
        }
    }
}

fn id_index<K>(id: vizier_core::DenseId<K>) -> Result<usize, ToolError> {
    usize::try_from(id.index()).map_err(|_| ToolError::ManifestReference)
}

fn require_end(arguments: &mut impl Iterator<Item = OsString>) -> Result<(), ToolError> {
    if arguments.next().is_some() {
        return Err(ToolError::Usage);
    }
    Ok(())
}

fn path_argument(value: Option<OsString>) -> Result<PathBuf, ToolError> {
    value.map(PathBuf::from).ok_or(ToolError::Usage)
}

#[cfg(feature = "oracle-grammar")]
fn read_source(path: &Path) -> Result<String, ToolError> {
    if path.as_os_str() == "-" {
        let mut source = String::new();
        io::stdin().read_to_string(&mut source)?;
        Ok(source)
    } else {
        fs::read_to_string(path).map_err(Into::into)
    }
}

#[cfg(feature = "oracle-grammar")]
fn print_audit(report: &CoverageReport, compiler_hash: [u8; 32]) {
    println!("compiler: {}", format_hash(compiler_hash));
    println!("cards: {}", report.cards.len());
    for (status, count) in &report.by_status {
        println!("status {}: {count}", status.code());
    }
    for (reason, count) in &report.by_reason {
        println!("reason {}: {count}", reason.code());
    }
    for card in report
        .cards
        .iter()
        .filter(|card| !card.diagnostics.is_empty())
    {
        print_card_failures(card);
    }
}

fn format_hash(value: [u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in value {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}

#[cfg(feature = "oracle-grammar")]
fn print_card_failures(card: &CardCoverage) {
    println!("card {}: {}", card.oracle_id, card.status.code());
    for diagnostic in &card.diagnostics {
        println!(
            "  {} face={:?} ability={:?} bytes={}..{}: {}",
            diagnostic.reason.code(),
            diagnostic.face,
            diagnostic.ability,
            diagnostic.source_start,
            diagnostic.source_end,
            diagnostic.detail
        );
    }
}

#[cfg(feature = "oracle-grammar")]
fn write_evidence(
    source: &str,
    evidence_path: &Path,
    compile: impl Fn(
        &str,
        &vizier_rules::Ruleset,
    ) -> Result<vizier_content_magic_compiler::CompiledCard, Box<CardCoverage>>,
) -> Result<EvidenceManifest, ToolError> {
    let evidence = source_evidence(source, compile)?;
    create_parent(evidence_path)?;
    fs::write(evidence_path, evidence.to_text())?;
    Ok(evidence)
}

#[cfg(feature = "oracle-grammar")]
fn source_evidence(
    source: &str,
    compile: impl Fn(
        &str,
        &vizier_rules::Ruleset,
    ) -> Result<vizier_content_magic_compiler::CompiledCard, Box<CardCoverage>>,
) -> Result<EvidenceManifest, ToolError> {
    let ruleset = default_ruleset()?;
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            compile(line, &ruleset)
                .map_err(vizier_content_magic_compiler::CardPackCompileError::Compilation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    draft_evidence(&cards).map_err(Into::into)
}

fn create_parent(path: &Path) -> Result<(), ToolError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

#[derive(Debug)]
enum ToolError {
    #[cfg(feature = "oracle-grammar")]
    OracleGrammar(String),
    #[cfg(not(feature = "oracle-grammar"))]
    OracleGrammarFeatureRequired,
    Usage,
    Io(std::io::Error),
    #[cfg(feature = "oracle-grammar")]
    Ruleset(vizier_rules::RulesetError),
    #[cfg(feature = "oracle-grammar")]
    Evidence(vizier_content_magic_compiler::EvidenceError),
    Artifact(vizier_content_magic_compiler::ArtifactError),
    Release(PartsError),
    #[cfg(feature = "oracle-grammar")]
    Ledger(vizier_content_magic_compiler::LedgerError),
    #[cfg(feature = "oracle-grammar")]
    ArtifactCompilation(vizier_content_magic_compiler::CardPackCompileError),
    #[cfg(feature = "oracle-grammar")]
    Catalog(vizier_content_magic_compiler::CatalogError),
    #[cfg(feature = "oracle-grammar")]
    SetImport(ScryfallSetImportError),
    #[cfg(feature = "oracle-grammar")]
    SetAdmission {
        inventory: PathBuf,
        error: Box<Self>,
    },
    Json(serde_json::Error),
    ArtifactOutOfDate,
    ManifestReference,
    ManifestRulesText(String),
}

impl fmt::Display for ToolError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(feature = "oracle-grammar")]
            Self::OracleGrammar(error) => write!(formatter, "Oracle Grammar: {error}"),
            #[cfg(not(feature = "oracle-grammar"))]
            Self::OracleGrammarFeatureRequired => {
                formatter.write_str("Magic source commands require a cardpack build with --features oracle-grammar")
            }
            Self::Usage => formatter.write_str(
                "usage: cardpack compiler-hash | cardpack audit|class-coverage SOURCE | \
                 cardpack refresh-set[s] --published-faces ARCHIVE SOURCE (INVENTORY CANDIDATES AUDIT)... | \
                 cardpack build-packs --published-faces ARCHIVE [--jobs N] (SOURCE EVIDENCE ARTIFACT)... | \
                 cardpack catalog-identity --published-faces ARCHIVE BASE SOURCE OUTPUT | \
                 cardpack evidence [--published-faces ARCHIVE [--jobs N]] SOURCE EVIDENCE | \
                 cardpack build|verify [--published-faces ARCHIVE] SOURCE EVIDENCE ARTIFACT | \
                 cardpack verify --published-faces ARCHIVE [--jobs N] SOURCE EVIDENCE DIRECTORY | \
                 cardpack release-write [--published-faces ARCHIVE [--jobs N]] [--first-release] SOURCE \
                 EVIDENCE LEDGER DIRECTORY | cardpack release-check DIRECTORY | \
                 cardpack manifest ARTIFACT OUTPUT",
            ),
            Self::Io(error) => write!(formatter, "I/O error: {error}"),
            #[cfg(feature = "oracle-grammar")]
            Self::Ruleset(error) => write!(formatter, "ruleset error: {error}"),
            #[cfg(feature = "oracle-grammar")]
            Self::Evidence(error) => write!(formatter, "evidence error: {error}"),
            Self::Artifact(error) => write!(formatter, "artifact error: {error}"),
            Self::Release(error) => write!(formatter, "release error: {error}"),
            #[cfg(feature = "oracle-grammar")]
            Self::Ledger(error) => write!(formatter, "ID ledger error: {error}"),
            #[cfg(feature = "oracle-grammar")]
            Self::ArtifactCompilation(error) => {
                write!(formatter, "artifact compilation error: {error}")
            }
            #[cfg(feature = "oracle-grammar")]
            Self::Catalog(error) => write!(formatter, "catalog error: {error}"),
            #[cfg(feature = "oracle-grammar")]
            Self::SetImport(error) => write!(formatter, "set import error: {error}"),
            #[cfg(feature = "oracle-grammar")]
            Self::SetAdmission { inventory, error } => {
                write!(formatter, "set admission for {}: {error}", inventory.display())
            }
            Self::Json(error) => write!(formatter, "JSON error: {error}"),
            Self::ArtifactOutOfDate => formatter.write_str("checked-in cardpack is out of date"),
            Self::ManifestReference => {
                formatter.write_str("cardpack manifest reference is invalid")
            }
            Self::ManifestRulesText(error) => {
                write!(formatter, "cardpack rules text is incomplete: {error}")
            }
        }
    }
}

impl Error for ToolError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            #[cfg(feature = "oracle-grammar")]
            Self::Ruleset(error) => Some(error),
            #[cfg(feature = "oracle-grammar")]
            Self::Evidence(error) => Some(error),
            Self::Artifact(error) => Some(error),
            #[cfg(feature = "oracle-grammar")]
            Self::ArtifactCompilation(error) => Some(error),
            #[cfg(feature = "oracle-grammar")]
            Self::Catalog(error) => Some(error),
            #[cfg(feature = "oracle-grammar")]
            Self::SetImport(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<PartsError> for ToolError {
    fn from(error: PartsError) -> Self {
        Self::Release(error)
    }
}

#[cfg(feature = "oracle-grammar")]
impl From<vizier_content_magic_compiler::LedgerError> for ToolError {
    fn from(error: vizier_content_magic_compiler::LedgerError) -> Self {
        Self::Ledger(error)
    }
}

impl From<std::io::Error> for ToolError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

#[cfg(feature = "oracle-grammar")]
impl From<vizier_rules::RulesetError> for ToolError {
    fn from(value: vizier_rules::RulesetError) -> Self {
        Self::Ruleset(value)
    }
}

#[cfg(feature = "oracle-grammar")]
impl From<vizier_content_magic_compiler::EvidenceError> for ToolError {
    fn from(value: vizier_content_magic_compiler::EvidenceError) -> Self {
        Self::Evidence(value)
    }
}

impl From<vizier_content_magic_compiler::ArtifactError> for ToolError {
    fn from(value: vizier_content_magic_compiler::ArtifactError) -> Self {
        Self::Artifact(value)
    }
}

#[cfg(feature = "oracle-grammar")]
impl From<vizier_content_magic_compiler::CardPackCompileError> for ToolError {
    fn from(value: vizier_content_magic_compiler::CardPackCompileError) -> Self {
        Self::ArtifactCompilation(value)
    }
}

#[cfg(feature = "oracle-grammar")]
impl From<ScryfallSetImportError> for ToolError {
    fn from(value: ScryfallSetImportError) -> Self {
        Self::SetImport(value)
    }
}

impl From<serde_json::Error> for ToolError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

#[cfg(test)]
#[path = "cardpack/game_tests.rs"]
mod game_tests;
