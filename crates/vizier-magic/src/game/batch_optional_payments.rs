//! Public APNAP elections made before applying an optional payment batch.

use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::any_player_sacrifice_damage::{Instruction, choice, finish};
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{DamageEvent, DamageRecipient, GameInt, ZoneChangeRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Spec {
    pub(super) opponents_only: bool,
    pub(super) sacrifice_source: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatchOptionalPaymentAnswer<Handle> {
    pub player: PlayerId,
    pub election: BatchPaymentElection<Handle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchPaymentElection<Handle> {
    Decline,
    Damage,
    Sacrifice(Vec<Handle>),
}

type Answer = BatchOptionalPaymentAnswer<ObjectId>;

fn players(engine: &MagicEngine, object: ObjectId, spec: Spec) -> Vec<PlayerId> {
    let controller = engine
        .stack_ability(object)
        .map(|ability| ability.controller);
    engine
        .players_in_apnap_order()
        .into_iter()
        .filter(|player| {
            !spec.opponents_only
                || controller.is_some_and(|controller| {
                    engine
                        .rules_query()
                        .players_are_opponents(controller, *player)
                })
        })
        .collect()
}

pub(super) fn next(
    engine: &MagicEngine,
    object: ObjectId,
    instruction: &Instruction,
    answers: &[Answer],
) -> Result<Option<PlayerId>, EngineFault> {
    let spec = instruction
        .batch
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let players = players(engine, object, spec);
    if answers.len() > players.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut reserved = BTreeSet::new();
    for (answer, &player) in answers.iter().zip(&players) {
        if answer.player != player {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        match &answer.election {
            BatchPaymentElection::Decline | BatchPaymentElection::Damage => {}
            BatchPaymentElection::Sacrifice(objects) => {
                let available = choice(engine, instruction, player);
                if instruction.count == 0
                    || objects.len() != usize::from(instruction.count)
                    || objects.iter().any(|object| {
                        !available.candidates.contains(object) || !reserved.insert(*object)
                    })
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
        }
    }
    Ok(players.get(answers.len()).copied())
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
) -> MagicOutcome {
    let player = match next(engine, object, instruction, &[]) {
        Ok(Some(player)) => player,
        Ok(None) => return complete(engine, meta, object, instruction, &[]),
        Err(error) => return faulted(error),
    };
    let cursor = match InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        player,
        InFlightSubject::ResolutionAbility(object),
        choice(engine, instruction, player),
    ) {
        Ok(cursor) => cursor,
        Err(error) => return faulted(error),
    };
    engine.in_flight = Some(cursor);
    offer(engine)
}

fn offer(engine: &MagicEngine) -> MagicOutcome {
    engine.pending_object_group_decision().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedObjectGroup,
    )
}

pub(super) fn answer(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
    suspended: &InFlightAction,
    selected: Option<Vec<ObjectId>>,
) -> MagicOutcome {
    let election = match selected {
        Some(objects) if objects.is_empty() => BatchPaymentElection::Damage,
        Some(objects) => BatchPaymentElection::Sacrifice(objects),
        None => BatchPaymentElection::Decline,
    };
    let mut cursor = suspended.clone();
    cursor.batch_optional_payment_answers.push(Answer {
        player: meta.player,
        election,
    });
    match next(
        engine,
        object,
        instruction,
        &cursor.batch_optional_payment_answers,
    ) {
        Ok(Some(player)) => {
            if let Err(error) =
                cursor.continue_object_group_choice(player, choice(engine, instruction, player))
            {
                return faulted(error);
            }
            engine.in_flight = Some(cursor);
            offer(engine)
        }
        Ok(None) => {
            let answers = cursor.batch_optional_payment_answers.clone();
            cursor.refresh_hash();
            engine.in_flight = Some(cursor);
            complete(engine, meta, object, instruction, &answers)
        }
        Err(_) => rejected(CommandRejection::IllegalObjectDecision),
    }
}

pub(super) fn damage_proposal(
    engine: &MagicEngine,
    instruction: &Instruction,
    answers: &[Answer],
) -> Option<DamageEvent> {
    let recipients: Vec<_> = answers
        .iter()
        .filter(|answer| answer.election == BatchPaymentElection::Damage)
        .map(|answer| DamageRecipient::Player {
            game: engine.state.active_game_id(),
            player: answer.player,
            amount: GameInt::new(instruction.damage),
        })
        .collect();
    (!recipients.is_empty())
        .then(|| super::trigger_damage::proposal(&instruction.source, recipients))
}

pub(super) fn complete(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    instruction: &Instruction,
    answers: &[Answer],
) -> MagicOutcome {
    if !matches!(next(engine, object, instruction, answers), Ok(None)) {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    let mut sacrificed: Vec<ZoneChangeRequest> = Vec::new();
    for answer in answers {
        if let BatchPaymentElection::Sacrifice(objects) = &answer.election {
            for &object in objects {
                match super::forced_sacrifice::sacrifice_request(engine, object) {
                    Ok(request) => sacrificed.push(request),
                    Err(error) => return faulted(error),
                }
            }
        }
    }
    let damage = match damage_proposal(engine, instruction, answers) {
        Some(proposal) => match engine.damage_after_prevention(proposal) {
            Ok(damage) => damage,
            Err(error) => return faulted(error),
        },
        None => super::prevention::DamageResolution::Complete {
            damage: None,
            mutations: Vec::new(),
        },
    };
    finish(
        engine,
        meta,
        object,
        instruction,
        answers
            .iter()
            .any(|answer| answer.election != BatchPaymentElection::Decline),
        sacrificed,
        damage,
    )
}

pub(in crate::game) fn damage_anchor(answers: &[Answer]) -> Option<PlayerId> {
    answers
        .iter()
        .find(|answer| answer.election == BatchPaymentElection::Damage)
        .map(|answer| answer.player)
}

pub(in crate::game) fn resume_damage_proposal(
    engine: &MagicEngine,
    object: ObjectId,
    payer: PlayerId,
    answers: &[Answer],
) -> Result<DamageEvent, EngineFault> {
    let ability = engine
        .stack_ability(object)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let instruction = super::any_player_sacrifice_damage::instruction(engine, ability)?
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if damage_anchor(answers) != Some(payer)
        || next(engine, object, &instruction, answers)?.is_some()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    damage_proposal(engine, &instruction, answers).ok_or(EngineFault::InvalidInFlightChoices)
}

pub(super) fn validate_history(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let answers = &cursor.batch_optional_payment_answers;
    if answers.is_empty() {
        return Ok(());
    }
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let ability = engine
        .stack_ability(object)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let instruction = super::any_player_sacrifice_damage::instruction(engine, ability)?
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let next = next(engine, object, &instruction, answers)?;
    match &cursor.stage {
        InFlightStage::ObjectGroupChoice { .. } if next == Some(cursor.decision_player) => Ok(()),
        InFlightStage::DamageOrder { proposal, .. } if next.is_none() => {
            let raw = damage_proposal(engine, &instruction, answers)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            let super::prevention::DamageResolution::Choice(expected) =
                engine.rules_query().damage_after_prevention(raw, &[])?
            else {
                return Err(EngineFault::InvalidInFlightChoices);
            };
            if expected.proposal != *proposal {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            Ok(())
        }
        _ => Err(EngineFault::InvalidInFlightChoices),
    }
}
