//! Cold Oracle Grammar frontend for the cutover comparison.

use oracle_ir_grammar::{
    engine::Engine,
    export,
    model::{ir, value},
};
use serde::Deserialize;
use vizier_rules::Ruleset;

use crate::{
    CardCoverage, CardSource, CompiledCard, ComponentKind, CoverageStatus, Diagnostic, FrameSyntax,
    Layout, UnsupportedReason,
};

use crate::source::NormalizedFace;

use super::{LowerRequest, finish, finish_oracle_source, input, lower_and_record, prepare};

#[path = "compiler_oracle_grammar_alternates.rs"]
mod alternates;
#[path = "compiler_oracle_grammar_aura.rs"]
mod aura;
#[path = "compiler_oracle_grammar_casting.rs"]
mod casting;
#[path = "compiler_oracle_grammar_casting_forms.rs"]
mod casting_forms;
#[path = "compiler_oracle_grammar_dungeon.rs"]
mod dungeon;
#[path = "compiler_oracle_grammar_face_lowering.rs"]
mod face_lowering;
use face_lowering::lower_face;
#[path = "compiler_oracle_grammar_keyword_metadata.rs"]
mod keyword_metadata;
#[path = "compiler_oracle_grammar_keyword_presentation.rs"]
pub(crate) mod keyword_presentation;
#[path = "compiler_oracle_grammar_keywords.rs"]
mod keywords;
#[path = "compiler_oracle_grammar_leveler.rs"]
mod leveler;
#[path = "compiler_oracle_grammar_lowering.rs"]
mod lowering;
#[path = "compiler_oracle_grammar_prototype.rs"]
mod prototype;
#[path = "compiler_oracle_grammar_snapshot.rs"]
mod snapshot;
#[path = "compiler_oracle_grammar_station.rs"]
mod station;
pub use snapshot::OracleGrammarSnapshot;

#[path = "compiler_oracle_grammar_structured_casting.rs"]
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
    readings: Vec<Reading>,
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

#[derive(Deserialize)]
struct Reading {
    card: ir::Card,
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
        compile_with_reading(source, ruleset, |face| self.read(face))
    }

    fn read(&self, face: &export::SourceFace) -> Result<ir::Card, String> {
        let outcome: Outcome =
            value::from_value(export::outcome(&self.0, face)).map_err(|error| error.to_string())?;
        outcome.unique_card().cloned()
    }
}

fn compile_with_reading(
    source: &CardSource,
    ruleset: &Ruleset,
    mut reading: impl FnMut(&export::SourceFace) -> Result<ir::Card, String>,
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
    if card.dungeon.is_some() {
        return dungeon::compile(card, coverage, ruleset, &mut reading);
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
    let single_reading = if let ([face], [exported]) = (card.faces.as_slice(), exported.as_slice())
    {
        let location = Some((0, face.oracle_text.len()));
        let parsed = match read_face(0, face, exported, &mut reading) {
            Ok(parsed) => parsed,
            Err(detail) => return Err(refuse(coverage, location, None, detail)),
        };
        if face.type_line.card_types.as_slice() == ["Dungeon"] {
            return dungeon::compile_face(card, coverage, ruleset, &parsed);
        }
        Some(parsed)
    } else {
        None
    };
    let prototype_inset = if card.layout == Layout::Prototype
        || card.keywords.iter().any(|keyword| keyword == "Prototype")
        || single_reading.as_ref().is_some_and(prototype::declared)
    {
        let location = Some((0, card.faces[0].oracle_text.len()));
        let Some(parsed) = single_reading.as_ref() else {
            return Err(refuse(
                coverage,
                location,
                None,
                "Prototype needs one printed creature face",
            ));
        };
        let Some(inset) = prototype::bind(&mut card, &mut coverage, parsed) else {
            return Err(refuse(
                coverage,
                location,
                None,
                "unsupported Oracle AST Prototype inset",
            ));
        };
        Some(inset)
    } else {
        None
    };
    let mut abilities = Vec::new();
    let mut frame_origins = Vec::new();
    let mut faces = Vec::with_capacity(card.faces.len());
    let single_face = exported.len() == 1;
    let room = crate::compiler_room::has_room_faces(&card);
    let meld = (card.layout == Layout::Meld)
        .then(|| lowering::meld::Pair::for_source(&card.name, &card.components))
        .flatten();
    let mut kicker_costs = Vec::with_capacity(card.faces.len());
    let mut bare_equip = false;
    for (index, face) in card.faces.iter_mut().enumerate() {
        let location = Some((index, face.oracle_text.len()));
        let printed;
        let parsed = if let Some(parsed) = &single_reading {
            parsed
        } else {
            printed = match read_face(index, face, &exported[index], &mut reading) {
                Ok(parsed) => parsed,
                Err(detail) => return Err(refuse(coverage, location, None, detail)),
            };
            &printed
        };
        if index == 0 {
            bare_equip = keyword_metadata::has_bare_equip(parsed);
        }
        match lower_face(
            (index, card.layout, prototype_inset, meld),
            face,
            parsed,
            ruleset,
            &mut abilities,
            &mut coverage,
            frame_origins.len(),
        ) {
            Ok((origins, kicker, binding)) => {
                for origin in &origins {
                    if let crate::FrameSyntaxSubject::DeckRestriction(restriction) =
                        origin.value().subject
                    {
                        card.deck_restrictions.insert(restriction);
                    }
                    if let crate::FrameSyntaxSubject::CastingRestriction(restriction) =
                        origin.value().subject
                    {
                        if !single_face {
                            return Err(refuse(
                                coverage,
                                location,
                                None,
                                "casting restriction requires a face-local catalog field",
                            ));
                        }
                        card.casting_restrictions.insert(restriction);
                    }
                }
                frame_origins.extend(origins);
                kicker_costs.push(kicker);
                faces.push(binding);
            }
            Err((ability, detail)) => {
                return Err(refuse(coverage, location, Some(ability), detail));
            }
        }
        if room {
            // Add the rules-supplied unlock before binding the next face's printed programs.
            crate::compiler_room::intrinsic_face(
                &face.mana_symbols,
                index,
                ruleset,
                &mut abilities,
                &mut coverage,
            );
        }
    }
    if room {
        crate::compiler_room::assign_ordinals(&mut abilities);
    }
    keyword_metadata::normalize(&mut card, &frame_origins, &abilities, bare_equip);
    if let Err(detail) = finish_keywords(
        &mut card,
        &mut coverage,
        &frame_origins,
        &faces,
        &abilities,
        &kicker_costs,
    ) {
        return Err(refuse(coverage, None, None, detail));
    }

    let compiled = finish::finish_card(
        card,
        abilities,
        kicker_costs,
        input::FrameInput::OracleGrammar {
            frames: frame_origins,
            faces,
        },
        coverage,
        ruleset,
    )?;
    finish_oracle_source(compiled)
}

fn finish_keywords(
    card: &mut crate::NormalizedCard,
    coverage: &mut CardCoverage,
    frame_origins: &[FrameSyntax],
    faces: &[input::AstFace],
    abilities: &[crate::CompiledAbility],
    kicker_costs: &[Option<crate::KickerCost<crate::ManaCostExpr>>],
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
        crate::compiler_keywords::has_intrinsic_origin(frame_origins, "Devoid", None),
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
    keywords::finish(card, frame_origins, faces, abilities, kicker_costs)?;
    crate::compiler_job_select::remove_lowered_keyword(card, abilities);
    if coverage.mechanic_ids.contains("keyword.casualty") {
        card.keywords.retain(|keyword| keyword != "Casualty");
    }
    crate::compiler_saga::remove_lowered_keyword(card);
    crate::compiler_cipher::remove_lowered_keyword(card, abilities);
    crate::compiler_undying::finish_keywords(card, abilities, coverage);
    crate::compiler_modal::escalate::remove_lowered_keyword(card, abilities);
    crate::compiler_rebound::remove_lowered_keyword(card, abilities);
    crate::compiler_plot::remove_lowered_keyword(card, coverage);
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
    reading: &mut impl FnMut(&export::SourceFace) -> Result<ir::Card, String>,
) -> Result<ir::Card, String> {
    if exported.identity["face_index"].as_u64() != u64::try_from(index).ok()
        || exported.name != face.name
        || exported.text != face.oracle_text
    {
        return Err("Oracle face identity differs from the source".into());
    }
    reading(exported)
}

impl Outcome {
    fn unique_card(&self) -> Result<&ir::Card, String> {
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
                .map(|reading| &reading.card)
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
