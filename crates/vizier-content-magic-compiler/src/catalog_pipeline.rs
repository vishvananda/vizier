//! Magic policy for shared whole-catalog compilation and admission.
use super::{CatalogCompilationError, CatalogRulesTextPolicy, CompiledCatalog};
pub(super) use crate::catalog_builder::extension::AppendOrder;
use crate::{AbilityBinding, CompiledCard, DefinitionCatalog, IdLedger};
use vizier_content_text::catalog_compilation::{CatalogCompiler, build_admit_and_record};
use vizier_core::Hash256;
use vizier_rules::Ruleset;

pub(super) fn compile(
    base: &Ruleset,
    cards: Vec<CompiledCard>,
    canonical_hash: Option<Hash256>,
    text_policy: CatalogRulesTextPolicy,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    build_admit_and_record(
        Compiler::<Published> {
            output: std::marker::PhantomData,
            base,
            canonical_hash,
            text_policy,
            assembly: Assembly::Fresh,
            admitted_parent: None,
        },
        cards,
    )
    .map_err(|error| error.error)
}

/// A fresh build that keeps the ledger's IDs. Its catalog may have gaps.
pub(super) fn compile_release(
    base: &Ruleset,
    cards: Vec<CompiledCard>,
    ledger: &mut IdLedger,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    build_admit_and_record(
        Compiler::<Published> {
            output: std::marker::PhantomData,
            base,
            canonical_hash: None,
            text_policy: CatalogRulesTextPolicy::RequireComplete,
            assembly: Assembly::Release(ledger),
            admitted_parent: None,
        },
        cards,
    )
    .map_err(|error| error.error)
}

pub(super) fn extend(
    parent: &DefinitionCatalog,
    base: &Ruleset,
    cards: Vec<CompiledCard>,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    extend_with(
        parent,
        base,
        cards,
        None,
        CatalogRulesTextPolicy::RequireComplete,
        AppendOrder::LocalId,
        None,
    )
}

/// `extend` with the caller's canonical hash, rules-text policy and append
/// order: the compliance overlay compiler appends a case's synthetic
/// definitions to the admitted base in the order a fresh build would give
/// them, keeping every base ID.
pub(super) fn extend_with(
    parent: &DefinitionCatalog,
    base: &Ruleset,
    cards: Vec<CompiledCard>,
    canonical_hash: Option<Hash256>,
    text_policy: CatalogRulesTextPolicy,
    order: AppendOrder,
    admitted_parent: Option<&vizier_content_magic::AdmittedCatalog>,
) -> Result<CompiledCatalog, CatalogCompilationError> {
    extend_as::<Published>(
        parent,
        base,
        cards,
        canonical_hash,
        text_policy,
        order,
        admitted_parent,
    )
}

pub(super) fn extend_execution(
    parent: &vizier_content_magic::AdmittedCatalog,
    cards: Vec<CompiledCard>,
    execution_hash: Hash256,
) -> Result<super::CompiledExecutionCatalog, CatalogCompilationError> {
    extend_as::<Execution>(
        parent.catalog(),
        parent.ruleset(),
        cards,
        Some(execution_hash),
        CatalogRulesTextPolicy::AllowSyntheticOverlay,
        AppendOrder::Identity,
        Some(parent),
    )
}

fn extend_as<P: OutputPolicy>(
    parent: &DefinitionCatalog,
    base: &Ruleset,
    cards: Vec<CompiledCard>,
    canonical_hash: Option<Hash256>,
    text_policy: CatalogRulesTextPolicy,
    order: AppendOrder,
    admitted_parent: Option<&vizier_content_magic::AdmittedCatalog>,
) -> Result<P::Output, CatalogCompilationError> {
    let (named_sources, cards) = split_named_sources(parent, cards);
    let cards = crate::compiler_dungeon::with_dependencies(cards, base, Some(parent))?;
    build_admit_and_record(
        Compiler::<P> {
            output: std::marker::PhantomData,
            base,
            canonical_hash,
            text_policy,
            assembly: Assembly::Append(parent, order, named_sources),
            admitted_parent: admitted_parent.cloned(),
        },
        cards,
    )
    .map_err(|error| error.error)
}

/// Separate the cards that the parent already holds and that a new card
/// names. They only define a token (rule 111.11) and get no second row.
fn split_named_sources(
    parent: &DefinitionCatalog,
    cards: Vec<CompiledCard>,
) -> (Vec<CompiledCard>, Vec<CompiledCard>) {
    let wanted = cards
        .iter()
        .flat_map(|card| {
            card.named_token_dependencies()
                .filter(|name| *name != card.card.name)
        })
        .map(str::to_owned)
        .collect::<std::collections::BTreeSet<_>>();
    cards.into_iter().partition(|card| {
        wanted.contains(&card.card.name)
            && card.card.local_id.is_none()
            && parent.id_for_oracle(&card.card.oracle_id).is_some()
    })
}

enum Assembly<'a> {
    Fresh,
    Release(&'a mut IdLedger),
    /// With the cards of the parent that give a named token its definition.
    Append(&'a DefinitionCatalog, AppendOrder, Vec<CompiledCard>),
}

struct Compiler<'a, P> {
    output: std::marker::PhantomData<P>,
    base: &'a Ruleset,
    canonical_hash: Option<Hash256>,
    text_policy: CatalogRulesTextPolicy,
    assembly: Assembly<'a>,
    admitted_parent: Option<vizier_content_magic::AdmittedCatalog>,
}
struct Draft {
    admitted_parent: Option<vizier_content_magic::AdmittedCatalog>,
    catalog: DefinitionCatalog,
    ruleset: Ruleset,
    pending: Vec<crate::catalog_frame_syntax::PendingFrame>,
    abilities: Vec<AbilityBinding>,
    canonical_hash: Option<Hash256>,
    text_policy: CatalogRulesTextPolicy,
    /// The catalog of a release, which may hold reserved IDs.
    release: bool,
}
struct Admitted(Draft);

impl<P: OutputPolicy> CatalogCompiler for Compiler<'_, P> {
    type Input = Vec<CompiledCard>;
    type Draft = Draft;
    type Admitted = Admitted;
    type Output = P::Output;
    type Error = CatalogCompilationError;

    fn build(self, cards: Self::Input) -> Result<Draft, Self::Error> {
        for card in &cards {
            card.validate_sources()
                .map_err(CatalogCompilationError::Compilation)?;
        }
        let ruleset = crate::ruleset_for_cards(self.base, &cards)
            .map_err(CatalogCompilationError::Ruleset)?;
        let pending = crate::catalog_frame_syntax::prepare(&cards)
            .map_err(CatalogCompilationError::Catalog)?;
        let release = matches!(self.assembly, Assembly::Release(_));
        let (catalog, abilities) = match self.assembly {
            Assembly::Fresh => crate::catalog_builder::build_catalog_with_syntax(cards, &ruleset),
            Assembly::Release(ledger) => {
                crate::catalog_builder::build_release_catalog(cards, &ruleset, ledger)
            }
            Assembly::Append(parent, order, named_sources) => {
                crate::catalog_builder::extension::append(
                    parent,
                    cards,
                    named_sources,
                    &ruleset,
                    order,
                )
            }
        }
        .map_err(CatalogCompilationError::Catalog)?;
        Ok(Draft {
            admitted_parent: self.admitted_parent,
            catalog,
            ruleset,
            pending,
            abilities,
            canonical_hash: self.canonical_hash,
            text_policy: self.text_policy,
            release,
        })
    }

    fn admit(draft: Draft) -> Result<Admitted, Self::Error> {
        match &draft.admitted_parent {
            Some(parent) => {
                parent.validate_extension(&draft.catalog, &draft.ruleset, draft.text_policy)
            }
            None if draft.release => {
                vizier_content_magic::validate_release_catalog(&draft.catalog, &draft.ruleset)
            }
            None => vizier_content_magic::validate_catalog_with_policy(
                &draft.catalog,
                &draft.ruleset,
                draft.text_policy,
            ),
        }
        .map_err(|error| match error {
            crate::ArtifactError::RulesText(error) => CatalogCompilationError::RulesText(error),
            error => CatalogCompilationError::Admission(error),
        })?;
        Ok(Admitted(draft))
    }

    fn record(Admitted(draft): Admitted) -> Result<Self::Output, Self::Error> {
        P::record(draft)
    }
}

trait OutputPolicy {
    type Output;
    fn record(draft: Draft) -> Result<Self::Output, CatalogCompilationError>;
}
struct Published;
struct Execution;
impl OutputPolicy for Published {
    type Output = CompiledCatalog;
    fn record(draft: Draft) -> Result<CompiledCatalog, CatalogCompilationError> {
        let frame_syntax = crate::catalog_frame_syntax::bind(draft.pending, &draft.catalog)
            .map_err(CatalogCompilationError::Catalog)?;
        let canonical_hash = draft.canonical_hash.unwrap_or(frame_syntax.catalog_hash);
        let ability_syntax = crate::AbilityBindings {
            catalog_hash: frame_syntax.catalog_hash,
            records: draft.abilities,
        };
        let syntax_evidence =
            crate::syntax_evidence::project(&draft.catalog, &frame_syntax, &ability_syntax)
                .map_err(CatalogCompilationError::Catalog)?;
        Ok(CompiledCatalog {
            catalog: draft.catalog,
            ruleset: draft.ruleset,
            canonical_hash,
            frame_syntax,
            ability_syntax,
            syntax_evidence,
        })
    }
}

impl OutputPolicy for Execution {
    type Output = super::CompiledExecutionCatalog;
    fn record(draft: Draft) -> Result<Self::Output, CatalogCompilationError> {
        let frames = crate::catalog_frame_syntax::bind_records(draft.pending, &draft.catalog)
            .map_err(CatalogCompilationError::Catalog)?;
        // These are the same checked bindings, inventory identities, locations,
        // spans and unique subjects used to publish receipts. Execution consumes
        // the checks without claiming a publication carrier hash.
        crate::syntax_evidence::project_uses(&frames, &draft.abilities)
            .map_err(CatalogCompilationError::Catalog)?;
        let canonical_hash = draft
            .canonical_hash
            .ok_or(CatalogCompilationError::Catalog(
                crate::CatalogError::InvalidReference,
            ))?;
        Ok(super::CompiledExecutionCatalog {
            catalog: draft.catalog,
            ruleset: draft.ruleset,
            canonical_hash,
        })
    }
}

#[cfg(test)]
#[path = "catalog_execution_tests.rs"]
mod execution_tests;
