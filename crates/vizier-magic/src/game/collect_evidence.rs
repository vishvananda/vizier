//! CR 701.59: one graveyard subset payment shared by costs and instructions.

use vizier_content_magic::ResolutionPaymentCost;
use vizier_core::{ObjectId, PlayerId};

use super::query::RulesQuery;
use super::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::ObjectGroupChoiceSpec;
use crate::state::{ObjectLocation, ObjectReference, StackChoices, ZoneChangeRequest, ZoneKind};

/// The first part is independent of the evidence. In particular the event
/// card can belong to another player, or might already have left (CR 400.7).
#[derive(Clone, Copy)]
enum Arrival {
    NotRequired,
    Unavailable,
    Required(ObjectId),
}

pub(super) struct Payment {
    player: PlayerId,
    minimum: u16,
    arrival: Arrival,
}

impl Payment {
    pub(super) fn prompt(&self) -> String {
        let minimum = self.minimum;
        let action = match self.arrival {
            Arrival::NotRequired => "Collect evidence",
            Arrival::Required(_) | Arrival::Unavailable => {
                "Exile the triggering card and collect evidence"
            }
        };
        format!(
            "{action} {minimum}. Choose cards from your graveyard with total mana value {minimum} or greater, or decline."
        )
    }

    pub(super) fn accepts(&self, query: RulesQuery<'_>, selected: &[ObjectId]) -> bool {
        match self.arrival {
            Arrival::Unavailable => return false,
            Arrival::Required(card) if selected.contains(&card) => return false,
            Arrival::Required(_) | Arrival::NotRequired => {}
        }
        valid_selection(query, self.player, self.minimum, selected)
    }

    pub(super) fn plan(
        &self,
        engine: &MagicEngine,
        selected: Option<&[ObjectId]>,
    ) -> Result<(StackChoices, Vec<ZoneChangeRequest>), EngineFault> {
        let (mut choices, mut requests) = prepare(engine, self.player, self.minimum, selected)?;
        if let (Some(selected), Arrival::Required(card)) = (selected, self.arrival) {
            if selected.contains(&card) {
                return Err(EngineFault::DecisionRouting);
            }
            let request = super::zone_move::plan(
                engine,
                &crate::state::TargetRef::Object(card),
                engine.location(ZoneKind::Exile, None),
                engine.owner(card).ok_or(EngineFault::ZoneChange)?,
            )?
            .ok_or(EngineFault::ZoneChange)?;
            requests.insert(0, request);
            choices
                .ordered_objects
                .insert(0, ObjectReference::Live(card));
        } else if selected.is_some() && matches!(self.arrival, Arrival::Unavailable) {
            return Err(EngineFault::DecisionRouting);
        }
        Ok((choices, requests))
    }
}

fn graveyard_arrival(
    query: RulesQuery<'_>,
    captured: &[crate::state::TypedValue],
) -> Option<ObjectId> {
    let [crate::state::TypedValue::Object(ObjectReference::Live(card))] = captured else {
        return None;
    };
    let owner = query.owner(*card)?;
    let graveyard = query.optional_location(ZoneKind::Graveyard, Some(owner))?;
    let row = query.object(*card)?;
    (row.location == graveyard && !row.is_token()).then_some(*card)
}

pub(super) fn payment(query: RulesQuery<'_>, object: ObjectId) -> Option<Payment> {
    let ability = query.resolution_ability(object)?;
    let payment = query
        .pack
        .catalog()
        .ability(ability.definition)?
        .resolution_payment
        .as_ref()?;
    let ResolutionPaymentCost::CollectEvidence {
        minimum_mana_value,
        exile_event_card,
        ..
    } = payment.cost
    else {
        return None;
    };
    let player = super::triggers::resolution_trigger_player(query, &ability, payment.payer)?;
    let arrival = if exile_event_card {
        graveyard_arrival(query, &ability.captured).map_or(Arrival::Unavailable, Arrival::Required)
    } else {
        Arrival::NotRequired
    };
    Some(Payment {
        player,
        minimum: minimum_mana_value,
        arrival,
    })
}

/// Keep the two printed actions in order in both the payment preview and the
/// committed transaction. The chosen evidence moves as one batch.
pub(super) fn batches(
    engine: &MagicEngine,
    object: ObjectId,
    requests: Vec<ZoneChangeRequest>,
) -> Vec<Vec<ZoneChangeRequest>> {
    if requests.is_empty() {
        return Vec::new();
    }
    if requests.len() > 1
        && let Some(ability) = engine.rules_query().resolution_ability(object)
        && engine
            .pack
            .catalog()
            .ability(ability.definition)
            .is_some_and(with_arrival)
    {
        let mut requests = requests;
        let evidence = requests.split_off(1);
        return vec![requests, evidence];
    }
    vec![requests]
}

pub(super) fn with_arrival(definition: &vizier_content_magic::AbilityDefinition) -> bool {
    definition
        .resolution_payment
        .as_ref()
        .is_some_and(|payment| {
            matches!(
                payment.cost,
                ResolutionPaymentCost::CollectEvidence {
                    exile_event_card: true,
                    ..
                }
            )
        })
}

/// CostObjects(Performed, After, [0]) names only the first part's actual
/// arrival. A redirect or a prevented move yields no card in exile. Keep the
/// remaining inputs separately as evidence, even when their total exceeds N.
pub(super) fn receipt(
    requests: &[ZoneChangeRequest],
    events: &[crate::state::CommittedEvent],
    choices: &mut StackChoices,
) -> Result<(), EngineFault> {
    let first = requests.first().ok_or(EngineFault::DecisionRouting)?;
    let crate::state::ZoneDestination::Move { location, .. } = first.destination else {
        return Err(EngineFault::ZoneChange);
    };
    if choices.ordered_objects.first() != Some(&ObjectReference::Live(first.object)) {
        return Err(EngineFault::DecisionRouting);
    }
    let arrivals = super::zone_move::captured_committed_arrivals(events, &[first.object], location)
        .filter(|set| set.len() <= 1)
        .ok_or(EngineFault::ZoneChange)?;
    choices.ordered_objects = arrivals;
    Ok(())
}

pub(super) fn event(
    query: RulesQuery<'_>,
    object: ObjectId,
    outcome: vizier_content_magic::ResolutionPaymentOutcome,
) -> Option<crate::state::MagicEventKind> {
    if outcome != vizier_content_magic::ResolutionPaymentOutcome::Paid {
        return None;
    }
    let player = payment(query, object)?.player;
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
    let payment = payment(query, object)?;
    let player = payment.player;
    let mut candidates = candidates(query, player);
    if let Arrival::Required(card) = payment.arrival {
        candidates.retain(|candidate| *candidate != card);
    }
    let affordable = payment.accepts(query, &candidates);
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
    let mut choices = StackChoices {
        ordered_objects: selected
            .iter()
            .copied()
            .map(ObjectReference::Live)
            .collect(),
        ..StackChoices::default()
    };
    choices.set_collect_evidence(Some((minimum, choices.ordered_objects.clone())));
    Ok((choices, requests))
}

#[cfg(test)]
#[path = "collect_evidence_tests.rs"]
pub(crate) mod tests;
