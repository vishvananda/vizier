//! CR 702.72 linked triggers. Selection is not targeting; links retain exact
//! source and exile incarnations, and the leave trigger uses its own controller.
use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectId, EffectKind, EffectKindId, MagicEventKind, ObjectReference, RegionPlacement, RuleTag,
    RulesSource, StackAbilityState, TargetRef, TypedValue, ZoneChangeRequest, ZoneKind,
};

pub(super) const OPERATION: EffectKindId = EffectKindId(11);
pub(super) const RULE: RuleTag = RuleTag(702_072);

pub(super) fn is_entry(program: &vizier_rules::Program) -> bool {
    *program == vizier_content_magic::champion_program::entry()
}

pub(super) fn entry_plan(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    selection: (&TargetRef, &[ObjectReference]),
    sink: (
        &mut Vec<MagicEventKind>,
        &mut Vec<super::command::ConditionalZoneMovePlan>,
    ),
) -> Result<(), EngineFault> {
    let (source, chosen) = selection;
    let (mutations, conditional) = sink;
    let [ObjectReference::Live(chosen)] = chosen else {
        if chosen.is_empty() {
            if let TargetRef::Object(source_object) = source
                && engine.controller(*source_object) == Some(ability.controller)
                && let Some(request) = super::sacrifice::request(engine, source)?
            {
                conditional.push(super::command::ConditionalZoneMovePlan::Single {
                    request,
                    then: vec![],
                });
            }
            return Ok(());
        }
        return Err(EngineFault::InvalidResolutionEffect);
    };
    mutations.extend(super::linked_target_exile::begin(
        engine, effect_ids, ability, *chosen,
    )?);
    Ok(())
}

/// The linked markers that the leave trigger ends, and the moves of their
/// cards. The moves are those of a resolution, so each entry asks what it has to
/// ask, the host of an Aura among it (CR 303.4f).
pub(super) fn returning(
    engine: &MagicEngine,
    ability: &StackAbilityState,
) -> Result<(Vec<MagicEventKind>, Vec<ZoneChangeRequest>), EngineFault> {
    let exiler = engine
        .pack
        .catalog()
        .linked_ability_with_role(
            ability.definition,
            vizier_content_magic::AbilityLinkRole::Exiler,
        )
        .ok_or(EngineFault::AbilityDefinition)?;
    let identity = |reference: &ObjectReference| match reference {
        ObjectReference::Live(object) => Some(*object),
        ObjectReference::LastKnown(id) => engine
            .state
            .last_known
            .get(*id)
            .map(|snapshot| snapshot.object.id),
    };
    let mut requests = vec![];
    let mut mutations = vec![];
    for (id, effect) in engine.state.active_effects() {
        let EffectKind::Scheduled(scheduled) = &effect.kind else {
            continue;
        };
        if scheduled.operation != OPERATION
            || scheduled.event_kind != RULE
            || effect.captured != [TypedValue::AbilityDefinition(exiler)]
        {
            continue;
        }
        let RulesSource::Object(source) = &effect.source else {
            continue;
        };
        if identity(source).is_none() || identity(source) != identity(&ability.source) {
            continue;
        }
        for reference in &scheduled.tracked {
            let ObjectReference::Live(object) = reference else {
                continue;
            };
            if engine.state.active_object(*object).is_none()
                || engine
                    .state
                    .active_object(*object)
                    .map(|object| object.location)
                    != Some(engine.location(ZoneKind::Exile, None))
            {
                continue;
            }
            let owner = engine.owner(*object).ok_or(EngineFault::CreatureOwner)?;
            let request = ZoneChangeRequest::move_to(
                *object,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                super::actions::permanent(owner, engine.state.next_timestamp, false),
            );
            requests.push(request);
        }
        mutations.push(MagicEventKind::EffectRemoved {
            effect: id,
            before: Box::new(effect.clone()),
        });
    }
    Ok((mutations, requests))
}

pub(super) fn is_ability(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            is_entry(program)
                || *program == vizier_content_magic::champion_program::leave()
                || *program == vizier_content_magic::linked_target_exile_program::entry()
        })
}

#[cfg(test)]
#[path = "champion_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_support() {
    tests::champion_choice_checkpoint_exiles_shroud_and_return_uses_exact_link();
    tests::champion_does_not_return_a_departed_then_reexiled_successor();
}
