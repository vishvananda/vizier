//! CR 701.59: one graveyard subset payment shared by costs and instructions.

use vizier_content_magic::ResolutionPaymentCost;
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::ObjectGroupChoiceSpec;
use crate::state::{ObjectLocation, ObjectReference, StackChoices, ZoneChangeRequest, ZoneKind};

pub(super) fn payment(query: RulesQuery<'_>, object: ObjectId) -> Option<(PlayerId, u16)> {
    let ability = query.resolution_ability(object)?;
    let payment = query
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let ResolutionPaymentCost::CollectEvidence {
        minimum_mana_value, ..
    } = payment.cost
    else {
        return None;
    };
    let player = super::triggers::resolution_trigger_player(query, &ability, payment.payer)?;
    Some((player, minimum_mana_value))
}

pub(super) fn event(
    query: RulesQuery<'_>,
    object: ObjectId,
    outcome: vizier_content_magic::ResolutionPaymentOutcome,
) -> Option<crate::state::MagicEventKind> {
    if outcome != vizier_content_magic::ResolutionPaymentOutcome::Paid {
        return None;
    }
    let (player, _) = payment(query, object)?;
    let ability = query.resolution_ability(object)?;
    let parent = query.pack.catalog().ability(ability.definition)?;
    let ResolutionPaymentCost::CollectEvidence {
        reflexive_ordinal, ..
    } = parent.resolution_payment.as_ref()?.cost
    else {
        return None;
    };
    let reflexive = reflexive_ordinal.and_then(|ordinal| {
        query
            .pack
            .catalog()
            .ability_on_owner(parent.owner, ordinal)
            .map(|companion| (ability.source.clone(), companion))
    });
    Some(crate::state::MagicEventKind::EvidenceCollected {
        game: query.address().game,
        player,
        reflexive,
    })
}

/// Collection is complete only after the selected graveyard cards move.
pub(super) fn payment_events(
    events: Vec<crate::state::MagicEventKind>,
) -> (
    Vec<crate::state::MagicEventKind>,
    Vec<crate::state::MagicEventKind>,
) {
    events.into_iter().partition(|event| {
        !matches!(
            event,
            crate::state::MagicEventKind::EvidenceCollected { .. }
                | crate::state::MagicEventKind::PendingTriggersChanged { .. }
        )
    })
}

pub(super) fn candidates(query: RulesQuery<'_>, player: PlayerId) -> Vec<ObjectId> {
    query
        .optional_location(ZoneKind::Graveyard, Some(player))
        .map(|location| query.objects_in(location).to_vec())
        .unwrap_or_default()
}

/// The threshold is a total, not a card count; zero-mana-value cards may be
/// included, but neither duplicate cards nor a different graveyard may pay.
struct ManaValueRules<'a> {
    query: RulesQuery<'a>,
    location: Option<ObjectLocation>,
}
impl vizier_engine::object_cost_threshold::ThresholdRules for ManaValueRules<'_> {
    type Choice = ObjectId;
    type Object = ObjectId;
    fn contribution(&self, object: &ObjectId) -> Option<(ObjectId, i64)> {
        let location = self.location?;
        (self.query.object(*object)?.location == location).then_some(())?;
        Some((
            *object,
            self.query
                .object_reference_mana_value(&ObjectReference::Live(*object))?
                .get(),
        ))
    }
}

pub(super) fn valid_selection(
    query: RulesQuery<'_>,
    player: PlayerId,
    minimum: u16,
    selected: &[ObjectId],
) -> bool {
    selected_total(query, player, selected).is_some_and(|total| total >= i64::from(minimum))
}

pub(super) fn selected_total(
    query: RulesQuery<'_>,
    player: PlayerId,
    selected: &[ObjectId],
) -> Option<i64> {
    mana_value_total(
        query,
        query.optional_location(ZoneKind::Graveyard, Some(player)),
        selected,
    )
}

pub(super) fn mana_value_total(
    query: RulesQuery<'_>,
    location: Option<ObjectLocation>,
    selected: &[ObjectId],
) -> Option<i64> {
    vizier_engine::object_cost_threshold::selected_total(
        &ManaValueRules { query, location },
        selected,
    )
}

pub(super) fn current_choice(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let (player, minimum) = payment(query, object)?;
    let candidates = candidates(query, player);
    let affordable = valid_selection(query, player, minimum, &candidates);
    Some((
        player,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::CostPayment,
            minimum: 1,
            maximum: if affordable {
                u32::try_from(candidates.len()).ok()?
            } else {
                0
            },
            ordered: false,
            candidates,
        },
    ))
}

pub(super) fn prepare(
    engine: &MagicEngine,
    player: PlayerId,
    minimum: u16,
    selected: Option<&[ObjectId]>,
) -> Result<(StackChoices, Vec<ZoneChangeRequest>), EngineFault> {
    let Some(selected) = selected else {
        return Ok((StackChoices::default(), Vec::new()));
    };
    if !valid_selection(engine.rules_query(), player, minimum, selected) {
        return Err(EngineFault::DecisionRouting);
    }
    let destination = engine.location(ZoneKind::Exile, None);
    let mut requests = Vec::new();
    for object in selected {
        let owner = engine.owner(*object).ok_or(EngineFault::ZoneChange)?;
        let request = super::zone_move::plan(
            engine,
            &crate::state::TargetRef::Object(*object),
            destination,
            owner,
        )?
        .ok_or(EngineFault::ZoneChange)?;
        requests.push(request);
    }
    Ok((
        StackChoices {
            ordered_objects: selected
                .iter()
                .copied()
                .map(ObjectReference::Live)
                .collect(),
            ..StackChoices::default()
        },
        requests,
    ))
}

#[cfg(test)]
#[path = "collect_evidence_tests.rs"]
pub(crate) mod tests;
