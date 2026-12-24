//! Cold base/overlay compilation, independent of the match runtime.

#[cfg(test)]
#[path = "catalog_admission_tests.rs"]
mod admission_tests;
#[cfg(test)]
#[path = "catalog_compiler_tests.rs"]
mod tests;

use std::fmt;

use vizier_core::{CanonicalHasher, Hash256};
use vizier_rules::{Ruleset, RulesetError};

#[cfg(test)]
use crate::validate_rules_text_coverage;
use crate::{
    CardCompilerInput, CardCoverage, CatalogError, CompiledCard, DefinitionCatalog,
    RulesTextCoverageError, default_ruleset,
};
pub use vizier_content_magic::CatalogRulesTextPolicy;
#[path = "catalog_pipeline.rs"]
mod pipeline;

/// A file path; when set, `CatalogCompiler::extend_or_compile` appends to it
/// why an overlay could not be appended to an admitted base and was relinked.
pub const EXTEND_TRACE_ENV: &str = "VIZIER_CATALOG_EXTEND_TRACE";

/// Appends one line to the trace file `EXTEND_TRACE_ENV` names, when set.
fn trace(line: &str) {
    if let Some(path) = std::env::var_os(EXTEND_TRACE_ENV)
        && let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
    {
        use std::io::Write as _;
        let _ = writeln!(file, "catalog overlay {line}");
    }
}

fn hex(hash: Hash256) -> String {
    use std::fmt::Write as _;
    hash.0
        .iter()
        .fold(String::with_capacity(64), |mut text, byte| {
            let _ = write!(text, "{byte:02x}");
            text
        })
}

/// Admitted typed definitions, their identity and verified source records.
/// Runtime loaders independently enforce the selected host's capability gates.
pub struct CompiledCatalog {
    pub catalog: DefinitionCatalog,
    pub ruleset: Ruleset,
    pub canonical_hash: Hash256,
    pub frame_syntax: crate::FrameBindings,
    pub ability_syntax: crate::AbilityBindings,
    /// Cold verified receipts; separate from retained promotion evidence.
    pub syntax_evidence:
        vizier_content_text::syntax_evidence::SyntaxEvidence<crate::syntax_evidence::UseKey>,
}

/// Source-checked and admitted content for execution, without publication receipts.
/// The identity is the caller's existing synthetic base/overlay identity. This
/// type cannot provide retained evidence for cardpack promotion or publication.
pub struct CompiledExecutionCatalog {
    pub catalog: DefinitionCatalog,
    pub ruleset: Ruleset,
    pub canonical_hash: Hash256,
}
impl From<CompiledCatalog> for CompiledExecutionCatalog {
    fn from(compiled: CompiledCatalog) -> Self {
        Self {
            catalog: compiled.catalog,
            ruleset: compiled.ruleset,
            canonical_hash: compiled.canonical_hash,
        }
    }
}

/// Reuses compiled source cards while assembling isolated overlay catalogs.
/// The caller retains the admitted base runtime pack, so empty overlays need
/// neither catalog reconstruction nor repeated runtime verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogCompiler {
    ruleset: Ruleset,
    cards: Vec<CompiledCard>,
    base_hash: Hash256,
    /// The admitted base and the ruleset it was admitted under, which
    /// `extend_or_compile_cards` appends an overlay to without relinking.
    base_catalog: std::sync::Arc<DefinitionCatalog>,
    base_ruleset: Ruleset,
}

impl CatalogCompiler {
    /// Compiles the immutable base and returns it alongside the overlay compiler.
    ///
    /// # Errors
    /// Returns the first source, ruleset, catalog or rendering failure.
    pub fn prepare(
        inputs: Vec<CardCompilerInput>,
    ) -> Result<(Self, CompiledCatalog), CatalogCompilationError> {
        let ruleset = default_ruleset().map_err(CatalogCompilationError::Ruleset)?;
        let cards = compile_inputs(inputs, &ruleset)?;
        let base = compile_catalog(
            &ruleset,
            cards.clone(),
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )?;
        let compiler = Self {
            ruleset,
            cards,
            base_hash: base.canonical_hash,
            base_catalog: std::sync::Arc::new(base.catalog.clone()),
            base_ruleset: base.ruleset.clone(),
        };
        Ok((compiler, base))
    }

    /// Compiles an overlay, optionally using its caller's canonical input hash.
    /// Empty input reconstructs the base catalog and ignores `overlay_hash`.
    /// Callers serving repeated empty overlays should reuse their admitted base
    /// pack instead, avoiding both reconstruction and runtime verification.
    ///
    /// # Errors
    /// Returns the first source, ruleset, catalog or rendering failure.
    pub fn compile(
        &self,
        inputs: Vec<CardCompilerInput>,
        overlay_hash: Option<Hash256>,
    ) -> Result<CompiledCatalog, CatalogCompilationError> {
        self.compile_cards(self.compile_overlay(inputs)?, overlay_hash)
    }

    /// Compiles overlay sources against the compile ruleset, for `compile_cards`.
    ///
    /// # Errors
    /// Returns the first source compilation failure.
    pub fn compile_overlay(
        &self,
        inputs: Vec<CardCompilerInput>,
    ) -> Result<Vec<CompiledCard>, CatalogCompilationError> {
        compile_inputs(inputs, &self.ruleset)
    }

    /// Append against the admitted pack's ruleset when possible. A refused
    /// append falls back to a relink of the verified base and overlay sources.
    ///
    /// # Errors
    /// Returns the relink's first source, ruleset, catalog or rendering failure.
    pub fn extend_or_compile(
        &self,
        inputs: Vec<CardCompilerInput>,
        overlay_hash: Option<Hash256>,
    ) -> Result<CompiledCatalog, CatalogCompilationError> {
        if inputs.is_empty() {
            return self.compile_cards(Vec::new(), overlay_hash);
        }
        match Self::append_to_catalog(
            &self.base_catalog,
            &self.base_ruleset,
            &inputs,
            self.canonical_hash(overlay_hash, false),
        ) {
            Ok(compiled) => {
                trace(&format!(
                    "appended to base: {} overlay cards, pack {}",
                    inputs.len(),
                    hex(compiled.canonical_hash)
                ));
                return Ok(compiled);
            }
            Err(refusal) => trace(&format!("relinked; base append refused: {refusal}")),
        }
        self.compile(inputs, overlay_hash)
    }

    /// The overlay compiled against `ruleset` and appended to `parent`, or the
    /// refusal when that ruleset cannot compile or serve it or the pipeline
    /// refuses the append: the caller tries the next base or relinks.
    /// Append source inputs to a previously admitted catalog without reparsing
    /// its sources. The caller retains the source compiler for relink fallback.
    /// # Errors
    /// Refuses unsupported source, missing base capabilities or invalid output.
    pub fn append_to_catalog(
        parent: &DefinitionCatalog,
        ruleset: &Ruleset,
        inputs: &[CardCompilerInput],
        canonical_hash: Option<Hash256>,
    ) -> Result<CompiledCatalog, CatalogAppendError> {
        let cards =
            compile_inputs(inputs.to_vec(), ruleset).map_err(CatalogAppendError::Compilation)?;
        if requires_capabilities(ruleset, &cards) {
            return Err(CatalogAppendError::MissingBaseCapabilities);
        }
        pipeline::extend_with(
            parent,
            ruleset,
            cards,
            canonical_hash,
            CatalogRulesTextPolicy::AllowSyntheticOverlay,
            pipeline::AppendOrder::Identity,
            None,
        )
        .map_err(CatalogAppendError::Compilation)
    }

    /// Append sources while reusing exact, immutable base admission evidence.
    /// # Errors
    /// Refuses the same compilation/admission failures as `append_to_catalog`.
    pub fn append_to_admitted_catalog(
        parent: &vizier_content_magic::AdmittedCatalog,
        inputs: &[CardCompilerInput],
        canonical_hash: Option<Hash256>,
    ) -> Result<CompiledCatalog, CatalogAppendError> {
        let ruleset = parent.ruleset();
        let cards =
            compile_inputs(inputs.to_vec(), ruleset).map_err(CatalogAppendError::Compilation)?;
        if requires_capabilities(ruleset, &cards) {
            return Err(CatalogAppendError::MissingBaseCapabilities);
        }
        pipeline::extend_with(
            parent.catalog(),
            ruleset,
            cards,
            canonical_hash,
            CatalogRulesTextPolicy::AllowSyntheticOverlay,
            pipeline::AppendOrder::Identity,
            Some(parent),
        )
        .map_err(CatalogAppendError::Compilation)
    }

    /// Check and admit an overlay for execution under an explicit synthetic
    /// identity. Performs all source and admission checks, but does not create
    /// unused publication receipts or stamp them with an invented graph hash.
    /// # Errors
    /// Refuses the same source, binding and admission errors as the receipt-producing path.
    pub fn append_execution_to_admitted_catalog(
        parent: &vizier_content_magic::AdmittedCatalog,
        inputs: &[CardCompilerInput],
        execution_hash: Hash256,
    ) -> Result<CompiledExecutionCatalog, CatalogAppendError> {
        let ruleset = parent.ruleset();
        let cards =
            compile_inputs(inputs.to_vec(), ruleset).map_err(CatalogAppendError::Compilation)?;
        if requires_capabilities(ruleset, &cards) {
            return Err(CatalogAppendError::MissingBaseCapabilities);
        }
        Self::append_compiled_execution(parent, cards, execution_hash)
            .map_err(CatalogAppendError::Compilation)
    }

    /// Admit precompiled fixture cards with the synthetic overlay policy.
    ///
    /// # Errors
    /// Refuses missing source obligations, invalid definitions or unverifiable programs.
    pub fn append_compiled_execution(
        parent: &vizier_content_magic::AdmittedCatalog,
        cards: Vec<CompiledCard>,
        execution_hash: Hash256,
    ) -> Result<CompiledExecutionCatalog, CatalogCompilationError> {
        pipeline::extend_execution(parent, cards, execution_hash)
    }

    /// `compile` for already compiled overlay cards: relinks the whole base
    /// with the overlay interleaved.
    ///
    /// # Errors
    /// Returns the first ruleset, catalog or rendering failure.
    pub fn compile_cards(
        &self,
        overlay: Vec<CompiledCard>,
        overlay_hash: Option<Hash256>,
    ) -> Result<CompiledCatalog, CatalogCompilationError> {
        let empty = overlay.is_empty();
        let mut cards = self.cards.clone();
        cards.extend(overlay);
        compile_catalog(
            &self.ruleset,
            cards,
            self.canonical_hash(overlay_hash, empty),
            if empty {
                CatalogRulesTextPolicy::RequireComplete
            } else {
                CatalogRulesTextPolicy::AllowSyntheticOverlay
            },
        )
    }

    /// The base hash for an empty overlay; the base and overlay hashes combined
    /// when the caller names the overlay's; otherwise the pipeline's content hash.
    fn canonical_hash(&self, overlay_hash: Option<Hash256>, empty: bool) -> Option<Hash256> {
        if empty {
            return Some(self.base_hash);
        }
        overlay_hash.map(|overlay| Self::overlay_canonical_hash(self.base_hash, overlay))
    }

    /// The existing base/overlay input identity, also used by prepared-base callers.
    #[must_use]
    pub fn overlay_canonical_hash(base: Hash256, overlay: Hash256) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-cardpack-overlay-v1");
        hash.hash(base);
        hash.hash(overlay);
        hash.finish()
    }
}

/// A prepared base cannot serve this overlay; the caller may relink its sources.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogAppendError {
    MissingBaseCapabilities,
    Compilation(CatalogCompilationError),
}

impl fmt::Display for CatalogAppendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBaseCapabilities => {
                formatter.write_str("the overlay needs capabilities the base ruleset lacks")
            }
            Self::Compilation(error) => write!(formatter, "catalog append: {error}"),
        }
    }
}

impl std::error::Error for CatalogAppendError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::MissingBaseCapabilities => None,
            Self::Compilation(error) => Some(error),
        }
    }
}

fn requires_capabilities(base: &Ruleset, cards: &[CompiledCard]) -> bool {
    if cards.iter().any(|card| {
        crate::compiler_speed::required_capabilities(card)
            .union(&crate::compiler_ascend::required_capabilities(card))
            .any(|capability| !base.capabilities().contains(capability))
    }) {
        return true;
    }
    cards
        .iter()
        .flat_map(CompiledCard::all_abilities)
        .flat_map(crate::compiled_ability_capabilities::required_capabilities)
        .any(|capability| !base.capabilities().contains(&capability))
}

/// Links already compiled cards, admits their complete graph and programs, then
/// records source evidence under the caller's rendering policy.
///
/// # Errors
/// Returns the first ruleset, catalog or rendering failure.
pub fn compile_catalog(
    base_ruleset: &Ruleset,
    cards: Vec<CompiledCard>,
    canonical_hash: Option<Hash256>,
    rules_text_policy: CatalogRulesTextPolicy,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    let cards = link_catalog_dependencies(cards, base_ruleset)?;
    pipeline::compile(base_ruleset, cards, canonical_hash, rules_text_policy)
}

/// As [`compile_catalog`], for a release: each row and name keeps the ID that
/// the ledger holds, and the ledger takes the IDs of the new ones.
///
/// # Errors
/// Returns a catalog compilation error; the ledger is then unchanged.
pub fn compile_release_catalog(
    base_ruleset: &Ruleset,
    cards: Vec<CompiledCard>,
    ledger: &mut crate::IdLedger,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    let cards = link_catalog_dependencies(cards, base_ruleset)?;
    // A refused link gives no IDs.
    let mut next = ledger.clone();
    let compiled = pipeline::compile_release(base_ruleset, cards, &mut next)?;
    *ledger = next;
    Ok(compiled)
}

/// Collect the bundled and ability-owned definitions for a fresh catalog.
///
/// # Errors
/// Returns a catalog compilation error when a linked definition cannot compile.
pub fn link_catalog_dependencies(
    cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledCard>, CatalogCompilationError> {
    crate::compiler_dungeon::with_dependencies(cards, ruleset, None)
}

/// Append definitions without relinking the parent, then admit and record the graph.
///
/// # Errors
/// Refuses missing source receipts, invalid definitions and incompatible rules.
pub fn extend_catalog(
    parent: &DefinitionCatalog,
    base_ruleset: &Ruleset,
    cards: Vec<CompiledCard>,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    pipeline::extend(parent, base_ruleset, cards)
}

/// Compiles mixed Oracle and structured input through the same source boundary.
///
/// # Errors
/// Returns the first source compilation failure.
pub fn compile_inputs(
    inputs: Vec<CardCompilerInput>,
    ruleset: &Ruleset,
) -> Result<Vec<CompiledCard>, CatalogCompilationError> {
    inputs
        .into_iter()
        .map(|input| {
            input
                .compile(ruleset)
                .map_err(CatalogCompilationError::Compilation)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogCompilationError {
    Admission(crate::ArtifactError),
    Catalog(CatalogError),
    Compilation(Box<CardCoverage>),
    RulesText(RulesTextCoverageError),
    Ruleset(RulesetError),
}

impl fmt::Display for CatalogCompilationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Admission(error) => write!(formatter, "cardpack admission: {error}"),
            Self::Catalog(error) => write!(formatter, "cardpack catalog: {error}"),
            Self::Compilation(coverage) => write!(
                formatter,
                "card {} did not compile: {:?}",
                coverage.oracle_id, coverage.diagnostics
            ),
            Self::RulesText(error) => write!(formatter, "cardpack rules text: {error}"),
            Self::Ruleset(error) => write!(formatter, "cardpack ruleset: {error}"),
        }
    }
}

impl std::error::Error for CatalogCompilationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Admission(error) => Some(error),
            Self::Catalog(error) => Some(error),
            Self::RulesText(error) => Some(error),
            Self::Ruleset(error) => Some(error),
            Self::Compilation(_) => None,
        }
    }
}
