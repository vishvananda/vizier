//! Effect readers that consume recorded operands rather than physical successors.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::{AffectedSetPolicy, Duration, EffectKind, TypedValue};
use crate::{MagicEngine, SemanticCostSource, SemanticEffectState, SemanticObjectReference};

#[path = "semantic_cost_interceptions.rs"]
mod interceptions;

pub(super) fn admits(engine: &MagicEngine, effect: &SemanticEffectState) -> bool {
    match &effect.kind {
        EffectKind::Continuous(continuous) => {
            if continuous.affected
                == AffectedSetPolicy::Dynamic(crate::state::retained_static::SELECTOR)
            {
                return continuous.parts.is_empty()
                    && continuous.duration_conditions.is_empty()
                    && effect.captured.is_empty()
                    && effect.controller.is_some()
                    && matches!(effect.duration, Duration::UntilEndOfTurn(_))
                    && matches!(
                        effect.source,
                        SemanticCostSource::Object(SemanticObjectReference::Snapshot(_))
                    );
            }
            // These readers use the locked current objects and each registered
            // operation's own operands. Duration conditions likewise use only
            // the explicit live duration source and affected objects.
            let targets = match &continuous.affected {
                AffectedSetPolicy::Locked(targets)
                | AffectedSetPolicy::LockedSpellToPermanent(targets) => {
                    if targets.is_empty() || !targets.iter().all(present) {
                        return false;
                    }
                    Some(targets)
                }
                AffectedSetPolicy::Dynamic(selector)
                    if *selector == crate::state::SOURCE_ATTACHMENT_SELECTOR
                        && matches!(
                            effect.source,
                            SemanticCostSource::Object(SemanticObjectReference::Present(_))
                        ) =>
                {
                    None
                }
                AffectedSetPolicy::Dynamic(_) | AffectedSetPolicy::PerPart(_) => return false,
            };
            current_duration(&effect.duration)
                && !continuous.parts.is_empty()
                && continuous.parts.iter().all(|part| {
                    let Some(operation) =
                        engine.characteristic_rules.effect_operation(part.operation)
                    else {
                        return false;
                    };
                    part.captures(&effect.captured).is_some_and(|values| {
                        operation
                            .validate_part_capture_shape(&continuous.affected, values)
                            .is_ok()
                            && values.iter().all(|value| match value {
                                TypedValue::Object(reference) => targets.map_or_else(
                                    || present(reference),
                                    |targets| targets.contains(reference),
                                ),
                                TypedValue::Bool(_)
                                | TypedValue::Integer(_)
                                | TypedValue::Player(_)
                                | TypedValue::Component(_)
                                | TypedValue::AbilityDefinition(_)
                                | TypedValue::BasicLandType(_)
                                | TypedValue::CardDefinition(_)
                                | TypedValue::CardName(_)
                                | TypedValue::CreatureType(_)
                                | TypedValue::CardType(_)
                                | TypedValue::Color(_)
                                | TypedValue::KeywordAbility(_)
                                | TypedValue::Rule(_) => true,
                            })
                    })
                })
        }
        EffectKind::Replacement(_) | EffectKind::Prevention(_) | EffectKind::Query(_) => {
            interceptions::admits(effect)
        }
        EffectKind::DelayedTrigger(delayed) => {
            // Registered delayed readers retain their program and explicit
            // captures. Quoting a cost does not cross their future boundary.
            crate::game::schedule::registered_event_kind(delayed.event_kind)
                && engine.pack.catalog().ability(delayed.ability).is_some()
                && delayed.predicate.is_none()
                && delayed.cancellation_cost.is_none_or(|cost| cost.get() >= 0)
                && crate::game::effect_capture_layout::delayed_registration_disclosable(
                    engine.pack.catalog(),
                    effect.program,
                    delayed,
                    &effect.captured,
                )
                && crate::game::effect_capture_layout::registration_source_matches(
                    engine.pack.catalog(),
                    effect.program,
                    delayed,
                    match &effect.source {
                        SemanticCostSource::Object(reference) => Some(reference),
                        SemanticCostSource::Ability(_)
                        | SemanticCostSource::Rule(_)
                        | SemanticCostSource::Format(_) => None,
                    },
                    &effect.captured,
                )
                && current_duration(&effect.duration)
        }
        EffectKind::Scheduled(scheduled) => {
            // The registered schedule stores exact tracked occurrences. Source
            // comparisons use the captured incarnation, never a successor.
            scheduled.operation != crate::game::damage_history::DAMAGE_HISTORY_OPERATION
                && matches!(effect.source, SemanticCostSource::Object(_))
                && current_duration(&effect.duration)
                && crate::game::effect_capture_layout::linked_set_producer_matches(
                    engine.pack.catalog(),
                    effect.program,
                    scheduled,
                    &effect.captured,
                )
                && crate::game::effect_capture_layout::scheduled_layout(scheduled)
                    .is_some_and(|layout| layout.matches(&effect.captured))
        }
    }
}

fn present(reference: &SemanticObjectReference) -> bool {
    matches!(reference, SemanticObjectReference::Present(_))
}

pub(super) fn current_duration(duration: &crate::SemanticDuration) -> bool {
    match duration {
        Duration::Permanent
        | Duration::UntilEndOfTurn(_)
        | Duration::UntilEndOfCombat(_)
        | Duration::UntilNextTurn { .. }
        | Duration::DuringNextTurn { .. }
        | Duration::UntilNextStep { .. }
        | Duration::UntilOccurrence { .. } => true,
        Duration::ForecastReveal { source, .. }
        | Duration::UntilControllerUntap(source)
        | Duration::WhileSource(source)
        | Duration::WhileSourceControlled(source)
        | Duration::WhileSourceRemainsTapped { source, .. }
        | Duration::MiracleReveal { source, .. } => present(source),
        Duration::UntilEvent(_) | Duration::Uses(_) => false,
    }
}
