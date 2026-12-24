//! The manifest-dread branch of the canonical private library-choice owner.
use super::{Choice, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::resolve::{InstantResolutionEffects, start_resolving, stop_resolving};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, PerformedKeywordAction, RegionPlacement,
    RulesSource, ZoneChangeRequest, ZoneKind,
};
use vizier_core::ObjectId;

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack: ObjectId,
    choice: &Choice,
    selected: Option<ObjectId>,
) -> MagicOutcome {
    if (choice.top.is_empty() && selected.is_some())
        || (!choice.top.is_empty() && selected.is_none_or(|card| !choice.top.contains(&card)))
    {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let query = engine.rules_query();
    let mut mutations = Vec::new();
    let source = RulesSource::Object(ObjectReference::Live(stack));
    match crate::game::knowledge::objects_mutation(query, &source, choice.controller, &choice.top) {
        Ok(Some(event)) => mutations.push(event),
        Ok(None) => {}
        Err(error) => return faulted(error),
    }
    let mut manifested = Vec::new();
    if let Some(card) = selected
        && let Err(error) = crate::game::manifest::plan_cards(
            query,
            &[ObjectReference::Live(card)],
            choice.controller,
            &mut mutations,
            &mut manifested,
        )
    {
        return faulted(error);
    }
    let remainder = choice
        .top
        .iter()
        .copied()
        .filter(|card| Some(*card) != selected)
        .map(|card| {
            ZoneChangeRequest::move_to(
                card,
                query.address().game,
                query.location(ZoneKind::Graveyard, Some(choice.controller)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    let manifested_dread = MagicEventKind::KeywordActionPerformed {
        game: query.address().game,
        player: choice.controller,
        action: PerformedKeywordAction::ManifestDread,
        amount: 0,
        object: None,
        other: None,
    };
    let before_zone_change_batches = (!manifested.is_empty())
        .then_some(manifested)
        .into_iter()
        .collect();
    match query.object(stack).map(|object| &object.role) {
        Some(ObjectRole::Spell(_)) => {
            mutations.insert(0, start_resolving(engine, stack));
            engine.finish_instant(
                meta,
                stack,
                InstantResolutionEffects {
                    mutations,
                    before_zone_change_batches,
                    requests: remainder,
                    after: vec![manifested_dread],
                    ..Default::default()
                },
            )
        }
        Some(ObjectRole::StackAbility(_)) => {
            mutations.insert(0, start_resolving(engine, stack));
            let mut batches = Vec::new();
            if !remainder.is_empty() {
                batches.push(remainder);
            }
            batches.push(vec![ZoneChangeRequest::retire(stack)]);
            let after = vec![manifested_dread, stop_resolving(engine, stack)];
            engine.commit_with_state_based_plan(
                meta,
                source,
                BoundaryPlan {
                    before: mutations,
                    before_zone_change_batches,
                    zone_change_batches: batches,
                    after,
                    ..Default::default()
                },
                engine.priority_starter(),
            )
        }
        _ => faulted(EngineFault::StackObject),
    }
}

#[cfg(test)]
#[path = "manifest_dread_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_manifest_dread_regressions() {
    tests::manifest_dread_choice_is_private_mandatory_bounded_and_replayable();
}
