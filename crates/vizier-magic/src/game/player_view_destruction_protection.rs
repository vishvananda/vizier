//! Validate each visible protection against the effect or Aura in the recipient graph.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::CardDefId;

use crate::state::{EffectKind, TypedValue};
use crate::{
    AnalysisHandle, PlayerViewError, ReplacementChoiceKind, SemanticCostSource,
    SemanticDestructionProtectionOption as Protection, SemanticEffectHandle,
    SemanticObjectReference, SemanticPendingDestructionProtection, SemanticReferenceGraph,
    VisibleReplacementDecision,
};

const WRONG: PlayerViewError =
    PlayerViewError::InconsistentFact("decision.replacement.destruction");

pub(super) fn validate(
    decision: &VisibleReplacementDecision,
    graph: &SemanticReferenceGraph,
    pending: &SemanticPendingDestructionProtection,
) -> Result<(), PlayerViewError> {
    let bound = |handle| graph.battlefield.iter().any(|row| row.handle == handle);
    if decision.subject != pending.decision_player
        || decision.options.len() != pending.options.len()
        || !bound(pending.target)
        || pending.prior_objects.iter().any(|&object| !bound(object))
        || pending.prior.iter().any(|answer| !bound(answer.target))
    {
        return Err(WRONG);
    }
    for (ordinal, (visible, option)) in (1..).zip(decision.options.iter().zip(&pending.options)) {
        let (kind, source, definition) = match *option {
            Protection::Regeneration(effect) => {
                let (source, definition) = effect_source(
                    graph,
                    effect,
                    pending.target,
                    crate::state::REGENERATION_DESTROY_PREDICATE,
                )?;
                (ReplacementChoiceKind::Regeneration, source, definition)
            }
            Protection::DamageRemoval(effect) => {
                let (source, definition) = effect_source(
                    graph,
                    effect,
                    pending.target,
                    crate::state::DESTRUCTION_REMOVE_DAMAGE_PREDICATE,
                )?;
                (
                    ReplacementChoiceKind::DestructionRemoveDamage,
                    source,
                    definition,
                )
            }
            Protection::UmbraArmor(aura) if bound(aura) => {
                (ReplacementChoiceKind::UmbraArmor, Some(aura.0), None)
            }
            Protection::AuraIndestructible(aura) if bound(aura) => (
                ReplacementChoiceKind::AuraIndestructible,
                Some(aura.0),
                None,
            ),
            Protection::ShieldCounter(permanent) if permanent == pending.target => (
                ReplacementChoiceKind::ShieldCounter,
                Some(permanent.0),
                None,
            ),
            Protection::StaticRegeneration(permanent) if permanent == pending.target => {
                (ReplacementChoiceKind::Regeneration, Some(permanent.0), None)
            }
            Protection::CounterRemoval(permanent) if bound(permanent) => (
                ReplacementChoiceKind::DestructionRemoveDamage,
                Some(permanent.0),
                None,
            ),
            Protection::StaticRegeneration(_)
            | Protection::CounterRemoval(_)
            | Protection::UmbraArmor(_)
            | Protection::AuraIndestructible(_)
            | Protection::ShieldCounter(_) => return Err(WRONG),
        };
        if visible.id != ordinal
            || visible.kind != kind
            || visible.source != source
            || visible.source_definition != definition
        {
            return Err(WRONG);
        }
    }
    Ok(())
}

fn effect_source(
    graph: &SemanticReferenceGraph,
    handle: SemanticEffectHandle,
    target: AnalysisHandle,
    predicate: crate::state::PredicateId,
) -> Result<(Option<u64>, Option<CardDefId>), PlayerViewError> {
    let effect = graph
        .effects
        .iter()
        .find(|effect| effect.id == handle)
        .ok_or(WRONG)?;
    if !matches!(&effect.kind, EffectKind::Replacement(value) if value.predicate == Some(predicate))
        || effect.captured.first()
            != Some(&TypedValue::Object(SemanticObjectReference::Present(
                target,
            )))
    {
        return Err(WRONG);
    }
    let result = match effect.source {
        SemanticCostSource::Object(reference @ SemanticObjectReference::Present(source)) => {
            (Some(source.0), object_definition(graph, reference))
        }
        SemanticCostSource::Object(reference @ SemanticObjectReference::Snapshot(_)) => {
            (None, object_definition(graph, reference))
        }
        SemanticCostSource::Ability(source) => {
            let ability = graph
                .ability_snapshots
                .iter()
                .find(|ability| ability.handle == source)
                .ok_or(WRONG)?;
            (
                None,
                ability
                    .references
                    .source
                    .and_then(|reference| object_definition(graph, reference)),
            )
        }
        SemanticCostSource::Rule(_) | SemanticCostSource::Format(_) => return Err(WRONG),
    };
    Ok(result)
}

fn object_definition(
    graph: &SemanticReferenceGraph,
    reference: SemanticObjectReference,
) -> Option<CardDefId> {
    match reference {
        SemanticObjectReference::Snapshot(handle) => graph
            .snapshots
            .iter()
            .find(|row| row.handle == handle)?
            .representation
            .card_definition(),
        SemanticObjectReference::Present(handle) => graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
            .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
            .find(|row| row.handle == handle)?
            .representation
            .card_definition(),
    }
}
