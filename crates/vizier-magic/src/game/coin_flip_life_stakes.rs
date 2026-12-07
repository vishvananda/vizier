//! Resolution and continuation for Game of Chaos's repeated coin flips.

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, rejected};
use super::evaluator::ProgramEffect;
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::resolve::{start_resolving, stop_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};
use crate::state::{DecisionValue, ObjectReference, ObjectRole, RulesSource, TargetRef};

pub(super) fn begin_repeating_if_requested(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    matches!(
        effects,
        [ProgramEffect::ResolveRandomBinaryOutcome {
            repeating_life_stakes: true,
            ..
        }]
    )
    .then(|| match spell.choices.targets().next() {
        Some(target) => begin(engine, meta, spell_object, spell, target),
        None => faulted(EngineFault::ProgramEvaluation),
    })
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
) -> MagicOutcome {
    let TargetRef::Player(target) = *target else {
        return faulted(EngineFault::UnsupportedTeamTarget);
    };
    if target == spell.controller || engine.player(target).is_none() {
        return faulted(EngineFault::ProgramEvaluation);
    }
    round(
        engine,
        meta,
        spell_object,
        spell.controller,
        target,
        1,
        true,
    )
}

pub(super) fn validate(engine: &MagicEngine, cursor: &InFlightAction) -> Result<(), EngineFault> {
    let InFlightSubject::ResolutionSpell(spell_object) = cursor.subject else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let InFlightStage::CoinFlipDecision {
        target,
        controller,
        stake,
    } = cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if target == controller
        || stake <= 0
        || engine.player(target).is_none()
        || engine.player(controller).is_none()
        || !engine
            .state
            .objects()
            .get(spell_object)
            .is_some_and(|object| matches!(object.role, ObjectRole::Spell(_)))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseValue {
        decision_id,
        decision_revision,
        value,
    } = &command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.clone() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::CoinFlipDecision {
        target,
        controller,
        stake,
    } = cursor.stage
    else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != *decision_id
        || cursor.decision_revision != *decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || !matches!(value, DecisionValue::Bool(_))
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    if let Err(error) = validate(engine, &cursor) {
        return faulted(error);
    }
    let DecisionValue::Bool(flip_again) = value else {
        unreachable!("validated coin-flip decision");
    };
    let outcome = if *flip_again {
        let Some(next_stake) = stake.checked_mul(2) else {
            return faulted(EngineFault::ProgramEvaluation);
        };
        round(
            engine,
            meta,
            cursor.subject.object(),
            controller,
            target,
            next_stake,
            false,
        )
    } else {
        finish(engine, meta, cursor.subject.object())
    };
    engine.record_resumed_outcome(key, meta, command, outcome)
}

fn round(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    controller: PlayerId,
    target: PlayerId,
    stake: i64,
    first: bool,
) -> MagicOutcome {
    let (won, _rng_after, random_event) =
        match super::random_outcome::binary(engine, engine.state.rng) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
    let mut before = Vec::with_capacity(4);
    if first {
        before.push(start_resolving(engine, spell_object));
    }
    before.push(random_event);
    let changes = life_changes(won, controller, target, stake);
    for (player, amount) in changes {
        match super::trigger_life::change(engine.rules_query(), player, amount) {
            Ok(Some(event)) => before.push(event),
            Ok(None) => {}
            Err(error) => return faulted(error),
        }
    }
    let decision_player = next_decision_player(won, controller, target);
    engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        BoundaryPlan {
            before,
            ..BoundaryPlan::default()
        },
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(spell_object),
            player: decision_player,
            stage: InFlightStage::CoinFlipDecision {
                target,
                controller,
                stake,
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}

const fn life_changes(
    won: bool,
    controller: PlayerId,
    target: PlayerId,
    stake: i64,
) -> [(PlayerId, i64); 2] {
    if won {
        [(controller, stake), (target, -stake)]
    } else {
        [(controller, -stake), (target, stake)]
    }
}

const fn next_decision_player(won: bool, controller: PlayerId, target: PlayerId) -> PlayerId {
    if won { controller } else { target }
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
) -> MagicOutcome {
    let Some(owner) = engine.owner(spell_object) else {
        return faulted(EngineFault::SpellOwner);
    };
    let stack_exit = match super::adventure_layout::resolved_spell_move(
        engine.rules_query(),
        spell_object,
        owner,
    ) {
        Ok(request) => request,
        Err(error) => return faulted(error),
    };
    let suspended = engine.in_flight.take();
    let outcome = engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        BoundaryPlan {
            zone_change_batches: vec![vec![stack_exit]],
            after: vec![stop_resolving(engine, spell_object)],
            ..BoundaryPlan::default()
        },
        engine.priority_starter(),
    );
    if !outcome.accepted_boundary() {
        engine.in_flight = suspended;
    }
    outcome
}

#[cfg(test)]
pub(super) fn assert_coin_flip_life_stakes_contract() {
    let controller = PlayerId(1);
    let target = PlayerId(2);

    assert_eq!(
        life_changes(true, controller, target, 2),
        [(controller, 2), (target, -2)]
    );
    assert_eq!(
        life_changes(false, controller, target, 4),
        [(controller, -4), (target, 4)]
    );
    assert_eq!(next_decision_player(true, controller, target), controller);
    assert_eq!(next_decision_player(false, controller, target), target);
}
