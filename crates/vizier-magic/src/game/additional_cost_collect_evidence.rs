//! CR 701.59 / 601.2: mandatory evidence uses the ordinary cost continuation.
use super::super::collect_evidence;
use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ObjectReference, PlayerId, StackChoices, sacrifice};
use crate::state::{TargetRef, ZoneKind};
use vizier_content_magic::EvidenceRequirement;
use vizier_core::ObjectId;

pub(super) fn minimum(
    engine: &MagicEngine,
    requirement: EvidenceRequirement,
    choices: &StackChoices,
) -> Option<i64> {
    match requirement {
        EvidenceRequirement::Fixed(n) => Some(i64::from(n)),
        EvidenceRequirement::TargetManaValue => {
            let mut seen = std::collections::BTreeSet::new();
            for target in choices.targets() {
                let object = match target {
                    TargetRef::Object(object) => *object,
                    TargetRef::Player(_) | TargetRef::Team(_) => continue,
                };
                if engine.state.objects().get(object)?.location
                    == engine.location(ZoneKind::Battlefield, None)
                {
                    seen.insert(object);
                }
            }
            collect_evidence::mana_value_total(
                engine.rules_query(),
                Some(engine.location(ZoneKind::Battlefield, None)),
                &seen.into_iter().collect::<Vec<_>>(),
            )
        }
    }
}

fn objects(references: &[ObjectReference]) -> Option<Vec<ObjectId>> {
    references
        .iter()
        .map(|r| match r {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect()
}

/// Evidence precedes any static sacrifice taxes in the existing cost list.
/// A prefix quote must not mistake unchosen tax slots for selected evidence.
pub(super) fn prefix_count(
    engine: &MagicEngine,
    player: PlayerId,
    choices: &StackChoices,
) -> usize {
    let graveyard = engine.location(ZoneKind::Graveyard, Some(player));
    choices
        .ordered_objects
        .iter()
        .take_while(|reference| {
            matches!(reference, ObjectReference::Live(object)
            if engine.state.objects().get(*object).is_some_and(|state| state.location == graveyard))
        })
        .count()
}

pub(super) fn satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirement: EvidenceRequirement,
    choices: &StackChoices,
) -> bool {
    let count = prefix_count(engine, player, choices);
    let Some(selected) = objects(&choices.ordered_objects[..count]) else {
        return false;
    };
    engine.static_sacrifices_match(
        player,
        subject,
        &choices.ordered_objects[..count],
        &choices.ordered_objects[count..],
    ) && minimum(engine, requirement, choices).is_some_and(|minimum| {
        collect_evidence::selected_total(engine.rules_query(), player, &selected)
            .is_some_and(|total| total >= minimum)
    })
}

pub(super) fn has_completion(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirement: EvidenceRequirement,
    choices: &StackChoices,
) -> bool {
    let count = prefix_count(engine, player, choices);
    if engine
        .complete_static_sacrifices(player, subject, choices, count)
        .is_none()
        || objects(&choices.ordered_objects[..count])
            .and_then(|selected| {
                collect_evidence::selected_total(engine.rules_query(), player, &selected)
            })
            .is_none()
    {
        return false;
    }
    let available = collect_evidence::candidates(engine.rules_query(), player)
        .into_iter()
        .filter(|object| {
            !choices
                .collect_evidence
                .as_ref()
                .is_some_and(|(_, cards)| cards.contains(&ObjectReference::Live(*object)))
        })
        .collect::<Vec<_>>();
    minimum(engine, requirement, choices).is_some_and(|minimum| {
        collect_evidence::selected_total(engine.rules_query(), player, &available)
            .is_some_and(|total| total >= minimum)
    })
}

pub(super) fn pending(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    requirement: EvidenceRequirement,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let count = prefix_count(engine, player, choices);
    let Some(selected) = objects(&choices.ordered_objects[..count]) else {
        return Vec::new();
    };
    let Some(total) = collect_evidence::selected_total(engine.rules_query(), player, &selected)
    else {
        return Vec::new();
    };
    let mut pending = Vec::new();
    // A player may include extra evidence even after reaching the threshold.
    if count == choices.ordered_objects.len() {
        pending = collect_evidence::candidates(engine.rules_query(), player)
            .into_iter()
            .filter(|object| {
                !selected.contains(object)
                    && !choices
                        .collect_evidence
                        .as_ref()
                        .is_some_and(|(_, cards)| cards.contains(&ObjectReference::Live(*object)))
            })
            .collect();
    }
    if minimum(engine, requirement, choices).is_some_and(|minimum| total >= minimum)
        && choices.ordered_objects.len() - count < engine.static_sacrifice_count(subject)
    {
        pending.extend(engine.static_sacrifice_options(
            player,
            subject,
            &choices.ordered_objects[..count],
            &choices.ordered_objects[count..],
        ));
    }
    pending
}

pub(super) fn append(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    selected: &[ObjectReference],
    context: &mut sacrifice::PlanContext<'_>,
) -> Option<()> {
    // Prefix quotes can be below the threshold; complete plans pass `satisfied`.
    let objects = objects(selected)?;
    collect_evidence::valid_selection(engine.rules_query(), player, 0, &objects).then_some(())?;
    if selected.is_empty() {
        return Some(());
    }
    for (index, request, last_known) in engine.plan_exile_graveyard_cost(
        u16::try_from(selected.len()).ok()?,
        &[],
        selected,
        context.preceding_zone_changes,
        Some((player, Some(subject.object()))),
    )? {
        context.requests.push(vec![request]);
        context.locked_choices.ordered_objects[index] = ObjectReference::LastKnown(last_known);
    }
    Some(())
}

#[cfg(test)]
#[path = "additional_cost_collect_evidence_tests.rs"]
pub(in crate::game) mod tests;

pub(in crate::game) fn append_event(
    engine: &MagicEngine,
    ability: vizier_content_magic::AbilityDefId,
    player: PlayerId,
    events: &mut Vec<crate::state::MagicEventKind>,
) {
    if engine
        .pack
        .catalog()
        .ability(ability)
        .is_some_and(|ability| {
            ability.additional_costs.iter().any(|cost| {
                matches!(
                    cost,
                    vizier_content_magic::AdditionalCostDefinition::CollectEvidence(_)
                )
            })
        })
    {
        events.push(crate::state::MagicEventKind::EvidenceCollected {
            game: engine.state.active_game_id(),
            player,
            reflexive: None,
        });
    }
}

pub(in crate::game) fn append_mana_event(
    engine: &MagicEngine,
    selected: crate::ManaAbilityActivation,
    player: PlayerId,
    events: &mut Vec<crate::state::MagicEventKind>,
) {
    if let Some(ability) =
        engine.effective_activated_ability_definition(selected.source, selected.ability_ordinal)
    {
        append_event(engine, ability.id, player, events);
    }
}

#[cfg(test)]
#[path = "additional_cost_collect_evidence_activation_tests.rs"]
pub(crate) mod activation_tests;

pub(super) fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    collect_evidence::candidates(engine.rules_query(), player)
        .into_iter()
        .filter(|object| {
            !choices
                .ordered_objects
                .contains(&ObjectReference::Live(*object))
        })
        .collect()
}
