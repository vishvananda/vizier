//! Apply ordered as-enters choices to permanents introduced by resolving effects.
use crate::cardpack::EntryValueChoice;
use crate::game::in_flight::{EntryValueProgress, InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, MagicOutcome};
use crate::state::{
    DesignationState, EntryIntegerInstruction, EvaluationRequest, GameInt, MagicEventKind,
    ResolutionMutation, TypedValue,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::EntryValueKind;
use vizier_core::{ObjectId, PlayerId};

pub(super) struct Choice {
    object: ObjectId,
    player: PlayerId,
    pub(super) declarations: Vec<EntryValueChoice>,
    designations: Vec<DesignationState>,
    tribute: bool,
    /// Life the player agreed to pay for permanents that enter with this one.
    reserved_life: i64,
}

/// The life already offered for this entry batch by one player.
pub(in crate::game) fn reserved_life(
    view: &MagicEngine,
    cursor: &InFlightAction,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = cursor
        .evaluation
        .as_ref()
        .and_then(|evaluation| evaluation.requests.front())
    else {
        return Ok(0);
    };
    reserved_in(view, request, player)
}

fn reserved_in(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    player: PlayerId,
) -> Result<i64, EngineFault> {
    Ok(amount_of(&super::paid_life(view, request)?, player))
}

fn amount_of(payments: &BTreeMap<PlayerId, GameInt>, player: PlayerId) -> i64 {
    payments.get(&player).map_or(0, |amount| amount.get())
}

/// Run the entry programs of every proposed entrant with the recorded answers:
/// the accepted offers are paid with the entry. One pass over the entrants.
/// Each plan that commits is settled exactly once.
pub(in crate::game) fn settle_offers(
    view: &MagicEngine,
    mutations: &mut Vec<ResolutionMutation>,
) -> Result<(), EngineFault> {
    super::host::settle(view, mutations)?;
    let mut reveals = Vec::new();
    let mut sacrifices = Vec::new();
    let mut payments = crate::game::entry_object_payment::ObjectPayments::default();
    let mut counters = Vec::new();
    let mut first = None;
    let face_down = turned_face_down(mutations);
    super::visit(mutations, &mut |mut operand| {
        let object = operand.object();
        if face_down.contains(&object) {
            return Ok(());
        }
        let Some((player, abilities)) = operand.entry(view) else {
            return Ok(());
        };
        let settlement = crate::game::entry_payment::settle(
            view,
            player,
            object,
            &abilities,
            operand.designations(),
        )?;
        // An earlier entrant's sacrifice pays for that entrant only.
        let mut settlement = settlement;
        if settlement
            .sacrifices
            .iter()
            .any(|id| sacrifices.contains(id))
        {
            settlement.to_graveyard = true;
            settlement.sacrifices.retain(|id| !sacrifices.contains(id));
        }
        sacrifices.extend_from_slice(&settlement.sacrifices);
        // A card leaves a hand or exile for one entry only (rule 614.13b).
        if settlement
            .payments
            .discards
            .iter()
            .any(|card| payments.discards.contains(card))
            || settlement
                .payments
                .unexiled
                .iter()
                .any(|card| payments.unexiled.contains(card))
        {
            settlement.to_graveyard = true;
            settlement.payments = Default::default();
        }
        payments
            .discards
            .extend_from_slice(&settlement.payments.discards);
        payments
            .unexiled
            .extend_from_slice(&settlement.payments.unexiled);
        if !settlement.player_counters.is_empty() {
            counters.push((player, std::mem::take(&mut settlement.player_counters)));
        }
        operand.apply_entry_changes(view, &settlement)?;
        if !settlement.reveals.is_empty() {
            first.get_or_insert(object);
            reveals.extend(settlement.reveals.into_iter().map(|card| (player, card)));
        }
        Ok(())
    })?;
    if let Some(entrant) = first {
        let events = crate::game::entry_payment::reveal_events(view, entrant, &reveals)?;
        mutations.insert(0, ResolutionMutation::Events(events));
    }
    let requests = crate::game::entry_payment::payment_requests(view, &sacrifices, &payments)?;
    if !requests.is_empty() {
        mutations.insert(0, ResolutionMutation::ZoneChanges(requests));
    }
    let mut events = Vec::new();
    for (player, counters) in counters {
        crate::game::entry_payment::counter_events(view, player, &counters, &mut events)?;
    }
    if !events.is_empty() {
        mutations.push(ResolutionMutation::Events(events));
    }
    Ok(())
}

/// Admit the entrants of a movement that has no continuation for a question.
/// A question here is a fault: any answer would take the choice from its
/// controller. The others have nothing to answer and are settled.
pub(in crate::game) fn admit_unasked(
    view: &MagicEngine,
    mutations: &mut Vec<ResolutionMutation>,
) -> Result<(), EngineFault> {
    let request = EntryIntegerInstruction {
        match_id: view.state.header.match_id,
        complete: true,
        mutations: std::mem::take(mutations),
        answered: Vec::new(),
        defenders: Vec::new(),
        values: Vec::new(),
        recorded: None,
        copies_settled: false,
    };
    let open = super::has_open_choice(view, &request);
    *mutations = request.mutations;
    if open? {
        return Err(EngineFault::UnsupportedSpellProgram);
    }
    settle_offers(view, mutations)
}

/// A card turned face down before it enters has no printed ability to offer
/// (CR 708.3). One pass over the events of the plan.
pub(in crate::game) fn turned_face_down(mutations: &[ResolutionMutation]) -> BTreeSet<ObjectId> {
    mutations
        .iter()
        .filter_map(|mutation| {
            if let ResolutionMutation::Events(events) = mutation {
                Some(events)
            } else {
                None
            }
        })
        .flatten()
        .filter_map(|event| {
            if let MagicEventKind::FaceStateChanged { object, after, .. } = event
                && after.face_down.is_some()
            {
                Some(*object)
            } else {
                None
            }
        })
        .collect()
}

pub(super) fn choice(view: &MagicEngine, request: &EntryIntegerInstruction) -> Option<Choice> {
    let mut found = None;
    let face_down = turned_face_down(&request.mutations);
    // Read once: each entrant below looks up its own player.
    let payments = super::paid_life(view, request).ok()?;
    super::inspect(&request.mutations, &mut |operand| {
        let object = operand.object();
        if found.is_some()
            || request
                .values
                .iter()
                .any(|(answered, _)| *answered == object)
            || face_down.contains(&object)
        {
            return Ok(());
        }
        if let Some((player, abilities)) = operand.entry(view) {
            let tribute = crate::game::tribute::amount(&view.pack, &abilities).is_some();
            let declarations = if tribute {
                vec![EntryValueChoice::Value(EntryValueKind::Opponent)]
            } else {
                let mut declarations = view.pack.entry_value_choices(&abilities);
                crate::game::battle::add_protector_choice(
                    view,
                    player,
                    &abilities,
                    &mut declarations,
                );
                declarations
            };
            let reserved_life = amount_of(&payments, player);
            let needs_answer = declarations.iter().any(|choice| {
                !crate::game::entry_payment::skips(view, player, object, choice, reserved_life)
            });
            if needs_answer {
                found = Some(Choice {
                    object,
                    player,
                    declarations,
                    designations: operand.read_designations().to_vec(),
                    tribute,
                    reserved_life,
                });
            }
        }
        Ok(())
    })
    .ok()?;
    found
}

pub(in crate::game) fn declarations(
    view: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<EntryValueChoice>)> {
    if let Some(cursor) = &view.in_flight
        && cursor.subject.object() == object
        && let Some(EvaluationRequest::EntryInteger(request)) =
            cursor.evaluation.as_ref().and_then(|e| e.requests.front())
        && let Some(choice) = choice(view, request)
    {
        return Some((choice.player, choice.declarations));
    }
    let ability = view.rules_query().resolution_ability(object)?;
    let pair = crate::game::meld::printed_pair(view.rules_query(), ability.definition)?;
    let abilities = view
        .pack
        .abilities(pair.result)
        .iter()
        .map(|ability| ability.id)
        .collect::<Vec<_>>();
    Some((
        ability.controller,
        view.pack.entry_value_choices(&abilities),
    ))
}

/// The entrant of the next value question.
pub(super) fn entrant(view: &MagicEngine, request: &EntryIntegerInstruction) -> Option<ObjectId> {
    choice(view, request).map(|choice| choice.object)
}

pub(super) fn stage(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Option<(PlayerId, InFlightStage)> {
    let Choice {
        object,
        player,
        declarations,
        designations,
        reserved_life,
        ..
    } = choice(view, request)?;
    let chosen = declarations
        .iter()
        .take_while(|choice| {
            crate::game::entry_payment::skips(view, player, object, choice, reserved_life)
        })
        .map(|_| None)
        .collect::<Vec<_>>();
    Some((
        player,
        InFlightStage::EntryValues(Box::new(EntryValueProgress {
            chosen,
            copy: None,
            designations,
            copy_sources: Vec::new(),
        })),
    ))
}

pub(super) fn answer(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    chosen: &[Option<TypedValue>],
) -> Result<(), EngineFault> {
    let Choice {
        object,
        player,
        declarations,
        mut designations,
        tribute,
        reserved_life,
    } = choice(view, request).ok_or(EngineFault::InvalidInFlightCursor)?;
    crate::game::entry_values::validate_answers(
        view,
        player,
        object,
        reserved_life,
        &declarations,
        chosen,
    )?;
    if chosen.len() != declarations.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if tribute {
        let [Some(TypedValue::Player(opponent))] = chosen else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let mut designation = crate::game::entry_stored_integer::designation(
            view,
            vizier_content_magic::tribute::OPPONENT_SLOT,
            0.into(),
        );
        designation.kind = crate::state::CHOSEN_PLAYER_DESIGNATION;
        designation.value = TypedValue::Player(*opponent);
        designations.push(designation);
    } else {
        designations = crate::game::entry_values::stored_values(
            view,
            &declarations,
            chosen.to_vec(),
            designations,
        )?;
    }
    super::visit(&mut request.mutations, &mut |mut operand| {
        if operand.object() == object {
            operand.designations().clone_from(&designations);
            operand.add_chosen_counts(view)?;
        }
        Ok(())
    })?;
    request.values.push((object, chosen.to_vec()));
    Ok(())
}

pub(in crate::game) fn finish(
    view: &mut MagicEngine,
    cursor: &InFlightAction,
    chosen: &[Option<TypedValue>],
) -> MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = answer(view, request, chosen) {
        return crate::game::command::faulted(error);
    }
    if crate::game::tribute::is_spell_request(view, cursor.subject.object(), request) {
        return crate::game::tribute::advance_spell(view, cursor, evaluation);
    }
    view.in_flight = Some(cursor.clone());
    super::super::run(view, cursor.meta, cursor.subject.object(), evaluation, None)
}

pub(super) fn validate(
    view: &MagicEngine,
    cursor: &InFlightAction,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    let Choice {
        object,
        player,
        declarations,
        designations,
        reserved_life,
        ..
    } = choice(view, request).ok_or(EngineFault::InvalidInFlightCursor)?;
    let InFlightStage::EntryValues(progress) = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != player
        || progress.copy.is_some()
        || progress.designations != designations
        || progress.chosen.len() >= declarations.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    crate::game::entry_values::validate_answers(
        view,
        player,
        object,
        reserved_life,
        &declarations,
        &progress.chosen,
    )
}

pub(in crate::game) fn prepared_stage(
    view: &MagicEngine,
    evaluation: &crate::state::ProgramEvaluation,
) -> Result<InFlightStage, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    stage(view, request)
        .map(|(_, stage)| stage)
        .ok_or(EngineFault::InvalidInFlightCursor)
}
