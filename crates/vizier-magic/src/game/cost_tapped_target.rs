//! The condition is checked on chosen targets when the spell's total cost locks.
//! Generic reduction and its floor remain owned by the shared cost-adjustment engine.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{ObjectReference, StackChoices, TargetRef};
use vizier_content_magic::TargetPredicate;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn matches(
    engine: &MagicEngine,
    subject: InFlightSubject,
    source: ObjectId,
    caster: Option<PlayerId>,
    choices: &StackChoices,
) -> bool {
    let Some(caster) = caster else {
        return false;
    };
    matches!(subject, InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) if object == source)
        && choices
            .targets()
            .any(|target| tapped_target(engine, source, caster, target))
}

// Like other targeting discounts, this permits announcement when a legal
// target can activate it. Native casting locks and validates the actual price
// after targets are chosen; offering must not depend on a bounded search.
pub(super) fn can_offer(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> bool {
    let (InFlightSubject::Cast(source) | InFlightSubject::CastBack(source)) = subject else {
        return false;
    };
    let Ok(characteristics) = engine.current_characteristics_shared(source) else {
        return false;
    };
    if !characteristics.abilities.iter()
        .filter_map(|id| engine.pack.catalog().ability(*id))
        .flat_map(|ability| &ability.programs.continuous)
        .filter_map(|id| engine.pack.catalog().program(*id))
        .any(|program| matches!(vizier_content_magic::decode_static_cost_modifier(program),
            Ok(vizier_content_magic::StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. })))
    {
        return false;
    }
    engine
        .legal_target_groups_for_subject_with_choices(subject, choices)
        .iter()
        .any(|group| {
            group.maximum > 0
                && group.legal_targets.iter().any(|target| {
                    tapped_target(
                        engine,
                        source,
                        player,
                        &super::resolve_targets::target_ref(*target),
                    )
                })
        })
}

fn tapped_target(
    engine: &MagicEngine,
    source: ObjectId,
    caster: PlayerId,
    target: &TargetRef,
) -> bool {
    super::query::target_matches(
        engine,
        &TargetPredicate::TappedCreature,
        caster,
        &ObjectReference::Live(source),
        None,
        target,
    )
}

#[cfg(test)]
#[path = "cost_tapped_target_tests.rs"]
pub(crate) mod tests;
