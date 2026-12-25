#[path = "compiler_ability_sources.rs"]
mod ability_sources;
#[path = "compiler_frame_sources.rs"]
mod frame_sources;
#[cfg(feature = "oracle-grammar")]
#[path = "oracle_frontend_origins.rs"]
mod oracle_grammar_origins;
use super::{
    CardCoverage, CardSource, CompiledAbility, CompiledToken, NormalizedCard, StructuredAbility,
    compile_structured_card,
};
pub(super) use ability_sources::AbilitySources;
pub(super) use frame_sources::FrameSources;
#[cfg(feature = "oracle-grammar")]
pub(super) use oracle_grammar_origins::{AstFace, AstNode, OracleGrammarOrigins};
use vizier_rules::Ruleset;

#[derive(Debug, Clone)]
pub enum CardCompilerInput {
    Oracle(CardSource),
    Structured {
        source: CardSource,
        abilities: Vec<StructuredAbility>,
    },
}
impl CardCompilerInput {
    /// Compiles this typed input through normalization, IR verification, and
    /// coverage validation.
    ///
    /// # Errors
    ///
    /// Returns complete coverage diagnostics when the input is unsupported.
    pub fn compile(self, ruleset: &Ruleset) -> Result<CompiledCard, Box<CardCoverage>> {
        match self {
            Self::Oracle(source) => compile_oracle_input(source, ruleset),
            Self::Structured { source, abilities } => {
                compile_structured_card(source, &abilities, ruleset)
            }
        }
    }
}

fn compile_oracle_input(
    source: CardSource,
    ruleset: &Ruleset,
) -> Result<CompiledCard, Box<CardCoverage>> {
    #[cfg(feature = "oracle-grammar")]
    let detail = match crate::OracleGrammarCompiler::shared() {
        Ok(grammar) => return grammar.compile(&source, ruleset),
        Err(error) => error.to_string(),
    };
    #[cfg(not(feature = "oracle-grammar"))]
    let detail = {
        let _ = ruleset;
        "Oracle text compilation requires the oracle-grammar feature".to_owned()
    };
    let (_, coverage) = super::prepare::prepare_card(source)?;
    Err(source_failure(
        &coverage,
        crate::Diagnostic {
            reason: crate::UnsupportedReason::InvalidSource,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 0,
            detail,
        },
    ))
}
/// Construct through [`CardCompilerInput::compile`]. The input
/// path remains attached to owned edits and controls source-coverage admission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledCard {
    pub card: NormalizedCard,
    pub abilities: Vec<CompiledAbility>,
    pub kicker_costs: Vec<Option<crate::KickerCost<crate::ManaCostExpr>>>,
    /// Cold frame-source recognitions; not serialized into runtime cardpacks.
    pub frame_syntax: Vec<super::FrameSyntax>,
    pub tokens: Vec<CompiledToken>,
    pub coverage: CardCoverage,
    /// Literal names needed when linking selection predicates. Programs
    /// carry only their semantic identities, independent of catalog order.
    pub(crate) selection_names: std::collections::BTreeSet<String>,
    /// Embedded command-zone programs keyed by creator face and ability ordinal.
    pub(crate) emblems: crate::compiler_emblem::Definitions,
    // Only the source entry point chooses this contract. Clearing receipts on
    // an Oracle result must not turn it into origin-free structured input.
    pub(super) provenance: InputProvenance,
    pub(super) ability_sources: AbilitySources,
    pub(super) frame_sources: FrameSources,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum InputProvenance {
    #[cfg(feature = "oracle-grammar")]
    OracleGrammar(OracleGrammarOrigins),
    Structured,
}

pub(super) enum FrameInput {
    #[cfg(feature = "oracle-grammar")]
    OracleGrammar {
        frames: Vec<super::FrameSyntax>,
        token_links: crate::oracle_node::TokenLinks,
        faces: Vec<AstFace>,
    },
    Structured,
}

impl CompiledCard {
    #[cfg(feature = "oracle-grammar")]
    pub(crate) fn uses_oracle_grammar(&self) -> bool {
        matches!(&self.provenance, InputProvenance::OracleGrammar(_))
    }

    #[cfg(feature = "oracle-grammar")]
    pub(super) fn node_keyword_position(
        &self,
        face: usize,
        keyword: &str,
    ) -> Option<(usize, usize)> {
        let InputProvenance::OracleGrammar(origins) = &self.provenance else {
            return None;
        };
        origins.node_keyword_position(face, keyword, &self.abilities)
    }

    #[cfg(feature = "oracle-grammar")]
    pub(super) fn oracle_keyword_ordinal(&self, face: usize, keyword: &str) -> Option<u32> {
        let InputProvenance::OracleGrammar(origins) = &self.provenance else {
            return None;
        };
        origins.keyword_ordinal(face, keyword)
    }

    pub(crate) fn face_declares_devoid(&self, face_index: usize) -> bool {
        #[cfg(not(feature = "oracle-grammar"))]
        let _ = face_index;
        match &self.provenance {
            #[cfg(feature = "oracle-grammar")]
            InputProvenance::OracleGrammar(_) => self.has_intrinsic_keyword(face_index, "Devoid"),
            InputProvenance::Structured => false,
        }
    }

    pub(crate) fn has_intrinsic_keyword(&self, face_index: usize, keyword: &str) -> bool {
        #[cfg(not(feature = "oracle-grammar"))]
        let _ = (face_index, keyword);
        match &self.provenance {
            #[cfg(feature = "oracle-grammar")]
            InputProvenance::OracleGrammar(origins) => {
                crate::compiler_keywords::has_intrinsic_origin(
                    &self.frame_syntax,
                    keyword,
                    Some(face_index),
                ) || origins.declares(face_index, keyword)
            }
            InputProvenance::Structured => true,
        }
    }

    /// The keywords that node-lowered AST nodes declare, by face.
    #[cfg(all(test, feature = "oracle-grammar"))]
    pub(crate) fn declared_keywords(&self) -> Vec<(usize, &'static str)> {
        match &self.provenance {
            InputProvenance::OracleGrammar(origins) => origins.declared_keywords().collect(),
            InputProvenance::Structured => Vec::new(),
        }
    }

    pub(crate) fn validate_sources(&self) -> Result<(), Box<CardCoverage>> {
        self.validate_frame_sources()?;
        self.ability_sources
            .validate(&self.abilities, &self.tokens)
            .map_err(|diagnostic| source_failure(&self.coverage, diagnostic))
    }

    pub(crate) fn validate_frame_sources(&self) -> Result<(), Box<CardCoverage>> {
        let mut coverage = self.coverage.clone();
        match &self.provenance {
            InputProvenance::Structured => {
                if self.frame_syntax.is_empty() {
                    return Ok(());
                }
                coverage.diagnostics.push(crate::Diagnostic {
                    reason: crate::UnsupportedReason::InvalidSource,
                    face: None,
                    ability: None,
                    source_start: 0,
                    source_end: 0,
                    detail: "structured input cannot claim parsed Oracle frame receipts".into(),
                });
            }
            #[cfg(feature = "oracle-grammar")]
            InputProvenance::OracleGrammar(origins) => {
                crate::compiler_frame_coverage::validate_fields(
                    &self.card,
                    &self.kicker_costs,
                    &self.frame_syntax,
                    &mut coverage,
                );
                if let Err(diagnostic) = origins.validate(self) {
                    coverage.diagnostics.push(diagnostic);
                }
            }
        }
        if coverage.diagnostics.is_empty()
            && let Err(diagnostic) =
                self.frame_sources
                    .validate(&self.card, &self.kicker_costs, &self.frame_syntax)
        {
            coverage.diagnostics.push(diagnostic);
        }
        if coverage.diagnostics.is_empty() {
            Ok(())
        } else {
            coverage.status = crate::CoverageStatus::Unsupported;
            Err(Box::new(coverage))
        }
    }

    /// Extend a cold compilation input with only its transitive named
    /// card dependencies. The caller supplies names from its pinned input.
    ///
    /// # Errors
    /// Returns the dependency loader's error for a missing or refused name.
    pub fn with_named_conjure_dependencies<E>(
        mut graph: Vec<Self>,
        mut load: impl FnMut(&str) -> Result<Self, E>,
    ) -> Result<Vec<Self>, E> {
        if graph
            .iter()
            .all(|card| card.named_conjure_dependencies().next().is_none())
        {
            return Ok(graph);
        }
        let mut seen = graph
            .iter()
            .map(|card| card.card.name.clone())
            .collect::<std::collections::BTreeSet<_>>();
        let mut index = 0;
        while index < graph.len() {
            let mut linked = Vec::new();
            for name in graph[index].named_conjure_dependencies() {
                if seen.insert(name.to_owned()) {
                    linked.push(load(name)?);
                }
            }
            graph.extend(linked);
            index += 1;
        }
        Ok(graph)
    }

    /// Names of ordinary printed definitions this card must link in its pack.
    pub fn named_conjure_dependencies(&self) -> impl Iterator<Item = &str> {
        self.all_abilities()
            .flat_map(|ability| &ability.named_conjure)
            .map(String::as_str)
            .chain(self.named_token_dependencies())
            .chain(self.specialize_version_names())
    }

    /// Names of the versions of a card that can specialize. The card does
    /// nothing without them, so it is supported only when they all are.
    pub(crate) fn specialize_version_names(&self) -> impl Iterator<Item = &str> {
        let card = &self.card;
        let specializes = card.keywords.iter().any(|keyword| keyword == "Specialize");
        card.components
            .iter()
            .filter(move |part| {
                specializes
                    && part.kind == crate::ComponentKind::ComboPiece
                    && part.name != card.name
            })
            .map(|part| part.name.as_str())
    }

    /// Names of the cards that give a token of this card its characteristics:
    /// a token that only a name means is the card of that name (rule 111.11).
    pub fn named_token_dependencies(&self) -> impl Iterator<Item = &str> {
        self.tokens
            .iter()
            .filter(|token| token.spec.named_card)
            .map(|token| token.spec.name.as_str())
    }

    pub(crate) fn all_abilities(&self) -> impl Iterator<Item = &CompiledAbility> + Clone {
        self.abilities
            .iter()
            .chain(self.tokens.iter().flat_map(|token| &token.abilities))
    }
}

pub(super) fn source_failure(
    coverage: &CardCoverage,
    diagnostic: crate::Diagnostic,
) -> Box<CardCoverage> {
    let mut coverage = coverage.clone();
    coverage.status = crate::CoverageStatus::Unsupported;
    coverage.diagnostics.push(diagnostic);
    Box::new(coverage)
}
