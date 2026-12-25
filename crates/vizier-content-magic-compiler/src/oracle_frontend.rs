//! Bind the selected Oracle readings to node-lowered definitions.

use oracle_ir_grammar::{
    engine::{CardNote, Engine},
    export,
    model::{ir, value},
};
use serde::Deserialize;
use vizier_rules::Ruleset;

use crate::{
    CardCoverage, CardSource, CompiledCard, ComponentKind, CoverageStatus, Diagnostic, FrameSyntax,
    Layout, UnsupportedReason,
};

use crate::oracle_node::{CompilePath, FaceRefusal};
use crate::source::NormalizedFace;

use super::{finish, finish_oracle_source, input, prepare};

#[path = "oracle_frontend_casting.rs"]
mod casting;
#[path = "oracle_frontend_casting_forms.rs"]
mod casting_forms;
#[path = "oracle_frontend_dungeon.rs"]
mod dungeon;
#[path = "oracle_frontend_keyword_metadata.rs"]
mod keyword_metadata;
#[path = "oracle_frontend_keyword_presentation.rs"]
pub(crate) mod keyword_presentation;
#[path = "oracle_frontend_keywords.rs"]
mod keywords;
#[path = "oracle_node_card.rs"]
pub(super) mod node;
#[path = "oracle_frontend_prototype.rs"]
mod prototype;
#[path = "oracle_frontend_snapshot.rs"]
mod snapshot;
pub use snapshot::OracleGrammarSnapshot;

#[path = "oracle_frontend_structured_casting.rs"]
pub(super) mod structured_casting;

/// A pinned grammar loaded once for a source compilation session.
pub struct OracleGrammarCompiler(Engine);

/// A failure to open the bundled grammar or its pinned export.
#[derive(Debug)]
pub enum OracleGrammarLoadError {
    EnvironmentOverride,
    BundledGrammar(String),
    ArchiveIo(std::io::Error),
    ArchiveDigestMismatch,
    ArchiveJson {
        line: usize,
        source: serde_json::Error,
    },
    UnsupportedFaceFormat {
        line: usize,
    },
    DuplicateFace {
        line: usize,
    },
}

impl std::fmt::Display for OracleGrammarLoadError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EnvironmentOverride => {
                formatter.write_str("ORACLE_GRAMMAR_DIR overrides the pinned grammar")
            }
            Self::BundledGrammar(detail) => formatter.write_str(detail),
            Self::ArchiveIo(error) => {
                write!(formatter, "read published Oracle AST archive: {error}")
            }
            Self::ArchiveDigestMismatch => formatter.write_str(
                "published Oracle AST archive does not match the pinned SHA-256 and size",
            ),
            Self::ArchiveJson { line, source } => {
                write!(formatter, "Oracle AST line {line}: {source}")
            }
            Self::UnsupportedFaceFormat { line } => write!(
                formatter,
                "unsupported Oracle AST face format on line {line}"
            ),
            Self::DuplicateFace { line } => write!(
                formatter,
                "duplicate Oracle AST face or printing on line {line}"
            ),
        }
    }
}

impl std::error::Error for OracleGrammarLoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ArchiveIo(error) => Some(error),
            Self::ArchiveJson { source, .. } => Some(source),
            Self::EnvironmentOverride
            | Self::BundledGrammar(_)
            | Self::ArchiveDigestMismatch
            | Self::UnsupportedFaceFormat { .. }
            | Self::DuplicateFace { .. } => None,
        }
    }
}

#[derive(Deserialize)]
struct Outcome {
    schema_version: u32,
    status: OutcomeStatus,
    semantic_readings: Option<usize>,
    readings: Vec<FaceReading>,
    stage: Option<String>,
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum OutcomeStatus {
    Unique,
    Ambiguous,
    Refused,
    Limit,
}

/// The selected reading of one face: its AST and the notes that display
/// attribution needs to select the same reading again.
#[derive(Clone, Deserialize)]
struct FaceReading {
    card: ir::Card,
    #[serde(default)]
    notes: Vec<CardNote>,
}

impl OracleGrammarCompiler {
    /// Reuse one bundled grammar for live source compilation in this process.
    ///
    /// # Errors
    /// Returns the same initialization failure as [`Self::load`].
    pub fn shared() -> Result<&'static Self, &'static OracleGrammarLoadError> {
        static GRAMMAR: std::sync::OnceLock<Result<OracleGrammarCompiler, OracleGrammarLoadError>> =
            std::sync::OnceLock::new();
        GRAMMAR.get_or_init(Self::load).as_ref()
    }

    /// Load the grammar bundled with this compiler build.
    ///
    /// # Errors
    /// Refuses an override or a failure to load the bundled grammar.
    pub fn load() -> Result<Self, OracleGrammarLoadError> {
        if std::env::var_os("ORACLE_GRAMMAR_DIR").is_some() {
            return Err(OracleGrammarLoadError::EnvironmentOverride);
        }
        Engine::load()
            .map(Self)
            .map_err(OracleGrammarLoadError::BundledGrammar)
    }

    /// Compile one JSONL record through the pinned Oracle Grammar frontend.
    ///
    /// # Errors
    /// Returns a coverage diagnostic for malformed source or unsupported semantics.
    pub fn compile_json_line(
        &self,
        line: &str,
        ruleset: &Ruleset,
    ) -> Result<CompiledCard, Box<CardCoverage>> {
        let source = serde_json::from_str(line)
            .map_err(|error| Box::new(super::invalid_json_coverage(&error, line.len())))?;
        self.compile(&source, ruleset)
    }

    /// Compile a complete supported face through the ordinary Vizier verifier.
    ///
    /// # Errors
    /// Returns a coverage diagnostic for parse, binding or lowering refusal.
    pub fn compile(
        &self,
        source: &CardSource,
        ruleset: &Ruleset,
    ) -> Result<CompiledCard, Box<CardCoverage>> {
        self.compile_with_path(source, ruleset).1
    }

    /// Compile from a live reading and record the actual branch for the audit.
    #[doc(hidden)]
    pub fn compile_with_path(
        &self,
        source: &CardSource,
        ruleset: &Ruleset,
    ) -> (CompilePath, Result<CompiledCard, Box<CardCoverage>>) {
        let mut path = CompilePath::Unselected;
        let result = compile_with_reading(
            source,
            ruleset,
            |face| self.read(face),
            &|| Ok(&self.0),
            &mut path,
        );
        (path, result)
    }

    /// Run node lowering over every ability of every face, including all refusals.
    ///
    /// # Errors
    /// Returns the detail when a face cannot be read.
    pub fn audit_nodes(
        &self,
        source: &CardSource,
    ) -> Result<Vec<crate::oracle_node::AbilityAudit>, crate::oracle_node::NodeAuditError> {
        audit_nodes_with_reading(source, |face| self.read(face))
    }

    fn read(&self, face: &export::SourceFace) -> Result<FaceReading, String> {
        let outcome: Outcome = value::from_value_serde(export::outcome(&self.0, face))
            .map_err(|error| error.to_string())?;
        outcome.unique_reading().cloned()
    }
}

fn audit_nodes_with_reading(
    source: &CardSource,
    mut reading: impl FnMut(&export::SourceFace) -> Result<FaceReading, String>,
) -> Result<Vec<crate::oracle_node::AbilityAudit>, crate::oracle_node::NodeAuditError> {
    use crate::oracle_node::NodeAuditError;
    let (card, _) = prepare::prepare_grammar_card(source.clone()).map_err(|coverage| {
        NodeAuditError(
            coverage
                .diagnostics
                .first()
                .map_or_else(|| "unsupported source".to_owned(), |d| d.detail.clone()),
        )
    })?;
    let mut audits = Vec::new();
    for (index, face) in source_faces(source, card.layout)
        .map_err(NodeAuditError)?
        .iter()
        .enumerate()
    {
        let read = reading(face).map_err(NodeAuditError)?;
        audits.extend(node::audit_printed_face(index, face, &read));
    }
    Ok(audits)
}

/// Compile a card from the reading of each face. Node lowering attributes
/// the source text of the abilities it admits with `display`'s engine.
fn compile_with_reading<'e>(
    source: &CardSource,
    ruleset: &Ruleset,
    mut reading: impl FnMut(&export::SourceFace) -> Result<FaceReading, String>,
    display: &dyn Fn() -> Result<&'e Engine, String>,
    path: &mut CompilePath,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let (mut card, mut coverage) = prepare::prepare_grammar_card(source.clone())?;
    if !coverage.diagnostics.is_empty() {
        coverage.status = CoverageStatus::Unsupported;
        return Err(Box::new(coverage));
    }
    if !matches!(
        (card.layout, card.faces.len()),
        (
            Layout::Normal
                | Layout::Scheme
                | Layout::Planar
                | Layout::Saga
                | Layout::Leveler
                | Layout::Prototype
                | Layout::Meld
                | Layout::Mutate
                | Layout::Case
                | Layout::Class,
            1
        ) | (
            Layout::Adventure
                | Layout::Prepare
                | Layout::ModalDfc
                | Layout::Split
                | Layout::Transform
                | Layout::Flip,
            2
        )
    ) {
        return Err(refuse(coverage, None, None, "unsupported face topology"));
    }
    if card.layout != Layout::Meld
        && card
            .components
            .iter()
            .any(|part| !matches!(part.kind, ComponentKind::ComboPiece | ComponentKind::Token))
    {
        return Err(refuse(coverage, None, None, "unsupported card components"));
    }
    // A battle's rules come from its type line. The engine has those of a
    // Siege, the front face of a transforming card (rules 310 and 712).
    if let Some((index, face)) = card.faces.iter().enumerate().find(|(index, face)| {
        face.type_line
            .card_types
            .iter()
            .any(|kind| kind == "Battle")
            && !node::siege_front(&card, *index)
    }) {
        let location = Some((index, face.oracle_text.len()));
        return Err(refuse(
            coverage,
            location,
            None,
            "the engine has only a Siege with a back face among battles",
        ));
    }
    if card.dungeon.is_some() {
        *path = CompilePath::Dungeon;
        return dungeon::compile(card, coverage, ruleset, &mut reading, display);
    }
    let exported = match source_faces(source, card.layout) {
        Ok(exported) if exported.len() == card.faces.len() => exported,
        Ok(_) => {
            return Err(refuse(
                coverage,
                None,
                None,
                "Oracle face count differs from the source",
            ));
        }
        Err(detail) => return Err(refuse(coverage, None, None, detail)),
    };
    // Select each reading once and keep its source position across faces.
    let mut readings = Vec::with_capacity(exported.len());
    for (index, (face, source)) in card.faces.iter().zip(&exported).enumerate() {
        match read_face(index, face, source, &mut reading) {
            Ok(read) => readings.push(read),
            Err(detail) => {
                return Err(refuse(
                    coverage,
                    Some((index, face.oracle_text.len())),
                    None,
                    detail,
                ));
            }
        }
    }
    // Only the selected AST can distinguish ability and flavor words
    // (CR 207.2c-d) from unsupported keywords. Lower the labelled
    // abilities with the rest of the face.
    // A partner ability is a typed permission of the card, so it owns the
    // source's partner keyword entries in the same way.
    let abilities = || readings.iter().flat_map(|reading| &reading.card.abilities);
    let tier_names = card
        .faces
        .iter()
        .zip(&readings)
        .flat_map(|(face, reading)| {
            crate::compiler_modal::tier_names(&reading.card.abilities, &face.oracle_text)
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let labels = abilities()
        .filter_map(keyword_presentation::presentation_label)
        .chain(abilities().flat_map(|ability| {
            crate::oracle_node::partner::keyword_labels(ability)
                .iter()
                .copied()
        }))
        .chain(tier_names.iter().map(String::as_str))
        // An offering ability owns the card's "Offering" keyword (702.48a).
        .chain(abilities().any(is_offering).then_some("Offering"));
    let hints = card.keywords.len();
    prepare::check_keywords(&mut card, &mut coverage, true, labels);
    // Normalization preserves source order when it sees an unplaced
    // hint. Removing a label can make the remaining keywords orderable.
    if card.keywords.len() < hints && card.keywords.len() > 1 {
        card.keywords = crate::source::order_keywords_by_oracle_text(
            std::mem::take(&mut card.keywords),
            source.oracle_text.as_deref(),
        );
    }
    if !coverage.diagnostics.is_empty() {
        coverage.status = CoverageStatus::Unsupported;
        return Err(Box::new(coverage));
    }
    let single_reading = match readings.as_slice() {
        [read] => Some(&read.card),
        [] | [_, _, ..] => None,
    };
    if let Some(parsed) = single_reading
        && card.faces[0].type_line.card_types.as_slice() == ["Dungeon"]
    {
        *path = CompilePath::Dungeon;
        return dungeon::compile_face(card, coverage, ruleset, parsed, display);
    }
    // Attribute the printed inset before Prototype materializes the second face.
    *path = CompilePath::Node;
    let lowered = node::lower(&card, &readings, &exported, ruleset, display);
    if card.layout == Layout::Prototype
        || card.keywords.iter().any(|keyword| keyword == "Prototype")
        || single_reading.is_some_and(prototype::declared)
    {
        let location = Some((0, card.faces[0].oracle_text.len()));
        let Some(parsed) = single_reading else {
            return Err(refuse(
                coverage,
                location,
                None,
                "Prototype needs one printed creature face",
            ));
        };
        if prototype::bind(&mut card, &mut coverage, parsed).is_none() {
            return Err(refuse(
                coverage,
                location,
                None,
                "unsupported Oracle AST Prototype inset",
            ));
        }
    }
    let lowered = match lowered {
        Ok(faces) => faces,
        Err(reason) => {
            coverage.status = CoverageStatus::Unsupported;
            for (index, (source, read)) in exported.iter().zip(&readings).enumerate() {
                for ability in node::audit_printed_face(index, source, read) {
                    for refusal in ability.refusals {
                        coverage.diagnostics.push(Diagnostic {
                            reason: UnsupportedReason::UnsupportedSyntax,
                            face: Some(index),
                            ability: Some(ability.ordinal),
                            source_start: 0,
                            source_end: source.text.len(),
                            detail: format!(
                                "{} at {} [{}]",
                                refusal.form,
                                refusal.path,
                                refusal.capability.code()
                            ),
                        });
                    }
                }
            }
            if coverage.diagnostics.is_empty() {
                coverage.diagnostics.push(Diagnostic {
                    reason: if reason == FaceRefusal::Layout {
                        UnsupportedReason::UnsupportedLayout
                    } else {
                        UnsupportedReason::UnsupportedSyntax
                    },
                    face: None,
                    ability: None,
                    source_start: 0,
                    source_end: 0,
                    detail: format!("Oracle face assembly refused: {reason:?}"),
                });
            }
            return Err(Box::new(coverage));
        }
    };
    node::compile(card, coverage, &readings, lowered, ruleset)
}

fn finish_keywords(
    card: &mut crate::NormalizedCard,
    coverage: &mut CardCoverage,
    frame_origins: &[FrameSyntax],
    faces: &[input::AstFace],
    abilities: &[crate::CompiledAbility],
    kicker_costs: &[Option<crate::KickerCost<crate::ManaCostExpr>>],
    performed: &[&str],
) -> Result<(), &'static str> {
    casting::retain_keywords(card);
    if card.faces.iter().any(|face| face.gift.is_some()) {
        card.keywords.retain(|keyword| keyword != "Gift");
    }
    casting_forms::finish(card, coverage);
    crate::compiler_mutate::finish(card, coverage);
    if card.layout == Layout::Case && coverage.mechanic_ids.contains("case.solve") {
        card.keywords.retain(|keyword| keyword != "Solved");
    }
    card.keywords.retain(|keyword| keyword != "Max speed");
    crate::compiler_devoid::apply_declaration(
        card,
        faces.iter().any(|face| face.declares("Devoid"))
            || crate::compiler_keywords::has_intrinsic_origin(frame_origins, "Devoid", None),
    );
    if coverage.mechanic_ids.contains("keyword.flanking")
        && !card.keywords.iter().any(|keyword| keyword == "Flanking")
    {
        card.keywords.push("Flanking".to_owned());
    }
    if coverage.syntax_forms.contains("keyword.level_up") {
        crate::compiler_leveler::apply(card, coverage);
    }
    if coverage.mechanic_ids.contains("keyword.station") {
        crate::compiler_station::apply(card);
    }
    crate::compiler_modal::remove_lowered_spree_keyword(card, abilities);
    keywords::finish(
        card,
        frame_origins,
        faces,
        abilities,
        kicker_costs,
        performed,
    )?;
    crate::compiler_job_select::remove_lowered_keyword(card, abilities);
    if coverage.mechanic_ids.contains("keyword.casualty") {
        card.keywords.retain(|keyword| keyword != "Casualty");
    }
    crate::compiler_saga::remove_lowered_keyword(card);
    crate::compiler_cipher::remove_lowered_keyword(card, abilities);
    crate::compiler_undying::finish_keywords(card, abilities, coverage);
    crate::compiler_modal::escalate::remove_lowered_keyword(card, abilities);
    crate::compiler_rebound::remove_lowered_keyword(card, abilities);
    crate::compiler_plot::remove_lowered_keyword(card, abilities);
    crate::compiler_dash::finish(card, coverage);
    crate::compiler_blitz::finish(card, coverage);
    crate::compiler_emerge::finish(card, coverage);
    crate::compiler_surge::finish(card, coverage);
    crate::compiler_offspring::finish(card, coverage);
    crate::compiler_squad::finish(card, coverage);
    crate::compiler_web_slinging::finish(card, coverage);
    if coverage.mechanic_ids.contains("warp") {
        card.keywords.retain(|keyword| keyword != "Warp");
    }
    if abilities
        .iter()
        .any(|ability| ability.mechanic_id == "casting.cascade")
    {
        card.keywords.retain(|keyword| keyword != "Cascade");
    }
    Ok(())
}

fn read_face(
    index: usize,
    face: &NormalizedFace,
    exported: &export::SourceFace,
    reading: &mut impl FnMut(&export::SourceFace) -> Result<FaceReading, String>,
) -> Result<FaceReading, String> {
    if exported.identity["face_index"].as_u64() != u64::try_from(index).ok()
        || exported.name != face.name
        || exported.text != face.oracle_text
    {
        return Err("Oracle face identity differs from the source".into());
    }
    reading(exported)
}

impl Outcome {
    fn unique_reading(&self) -> Result<&FaceReading, String> {
        if self.schema_version != ir::SCHEMA_VERSION {
            return Err(format!(
                "unexpected Oracle AST schema {}",
                self.schema_version
            ));
        }
        match self.status {
            OutcomeStatus::Unique if self.semantic_readings == Some(1) => self
                .readings
                .first()
                .ok_or_else(|| "missing unique Oracle reading".into()),
            OutcomeStatus::Unique | OutcomeStatus::Ambiguous => {
                Err("Oracle text has no unique semantic reading".into())
            }
            OutcomeStatus::Refused | OutcomeStatus::Limit => Err(format!(
                "Oracle Grammar {}: {}",
                self.stage.as_deref().unwrap_or("refused"),
                self.message.as_deref().unwrap_or("no detail"),
            )),
        }
    }
}

fn source_faces(source: &CardSource, layout: Layout) -> Result<Vec<export::SourceFace>, String> {
    // Normalize absence in the transport while retaining the whole record for
    // Oracle Grammar's face identity and cross-face context.
    let mut record = serde_json::to_value(source).map_err(|error| error.to_string())?;
    let fields = record.as_object_mut().ok_or("expected a source record")?;
    if source.card_faces.is_empty() {
        fields.remove("card_faces");
    } else {
        let faces = fields
            .get_mut("card_faces")
            .and_then(serde_json::Value::as_array_mut)
            .ok_or("expected a source face list")?;
        if layout == Layout::Prepare {
            let [_, inset] = faces.as_mut_slice() else {
                return Err("Prepare requires a validated inset face".into());
            };
            let types = inset["type_line"]
                .as_str()
                .ok_or("Prepare inset needs a type line")?;
            if let Some((head, tail)) = types.split_once('—') {
                // Local synthetic fixtures can carry a Prepare role marker.
                let subtypes = tail
                    .split_whitespace()
                    .filter(|kind| *kind != "Prepare")
                    .collect::<Vec<_>>();
                inset["type_line"] = serde_json::Value::String(if subtypes.is_empty() {
                    head.trim().to_owned()
                } else {
                    format!("{} — {}", head.trim(), subtypes.join(" "))
                });
            }
        }
        for face in faces {
            face.as_object_mut()
                .ok_or("expected a source face record")?
                .retain(|_, value| !value.is_null());
        }
    }
    fields.retain(|_, value| !value.is_null());
    export::scryfall(&[record])
}

fn refuse(
    mut coverage: CardCoverage,
    location: Option<(usize, usize)>,
    ability: Option<usize>,
    detail: impl Into<String>,
) -> Box<CardCoverage> {
    coverage.status = CoverageStatus::Unsupported;
    coverage.diagnostics.push(Diagnostic {
        reason: if location.is_some() {
            UnsupportedReason::UnsupportedSyntax
        } else {
            UnsupportedReason::UnsupportedLayout
        },
        face: location.map(|(face, _)| face),
        ability,
        source_start: 0,
        source_end: location.map_or(0, |(_, length)| length),
        detail: detail.into(),
    });
    Box::new(coverage)
}

/// True for an offering ability, also with its reminder text.
fn is_offering(ability: &oracle_ir_grammar::model::ir::Ability) -> bool {
    use oracle_ir_grammar::model::ir::Ability;
    let mut inner = ability;
    while let Ability::WithPresentation { ability, .. } = inner {
        inner = ability;
    }
    matches!(inner, Ability::Offering(..))
}
