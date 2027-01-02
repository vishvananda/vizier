//! Voluntary loss belongs to the selected game, not the enclosing match.

use super::command::{faulted, rejected};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    EventTransaction, ExecutionState, GameInstanceStatus, MagicEventKind, MatchStatus,
    PaymentRecord, PlayerParticipation, RuleTag, RulesSource, ZoneChangeContext, ZoneChangeRequest,
    propose_zone_changes,
};

const RULE: RuleTag = RuleTag(104);

#[path = "concession_chooser.rs"]
mod chooser;
#[path = "concession_resolution.rs"]
mod resolution;
pub(super) use resolution::ResolutionNext;
pub(super) use resolution::leaving_resolution;
pub(super) use resolution::multiplayer::Progress as MultiplayerProgress;

pub(super) fn submit(engine: &mut MagicEngine, meta: MagicCommandMeta) -> MagicOutcome {
    let player = engine.player(meta.player).expect("validated player");
    if !matches!(player.participation, PlayerParticipation::Playing) {
        return rejected(CommandRejection::GameEnded);
    }
    if engine.boundary_work.is_some()
        || !matches!(engine.active_game().execution, ExecutionState::Ready)
    {
        return rejected(CommandRejection::DecisionPending);
    }
    let mut events = match departure_plan(engine, meta, None) {
        Ok(events) => events,
        Err(error) => return faulted(error),
    };
    let ends_game = events.iter().any(|event| {
        matches!(
            event,
            MagicEventKind::MatchStatusChanged {
                after: MatchStatus::Ended { .. },
                ..
            } | MagicEventKind::GameInstanceStatusChanged {
                after: GameInstanceStatus::Complete { .. },
                ..
            }
        )
    });
    if ends_game
        && let Some(cursor) = engine.in_flight.as_ref()
        && super::morph::valid_cast_cursor(engine, cursor)
    {
        let object = cursor.subject.object();
        let announced = match super::morph::stack_entry(
            &engine.state,
            cursor.meta.player,
            object,
            super::morph::face_down_tag(engine, object),
            super::morph::cast_requirements(),
            PaymentRecord {
                payments: Vec::new(),
            },
        ) {
            Ok(entry) => entry,
            Err(error) => return faulted(error),
        };
        // Rule 708.9 reveals this announced stack object even though payment
        // never finished. Price and mana selections remain uncommitted.
        events = match departure_plan(engine, meta, Some(announced)) {
            Ok(events) => events,
            Err(error) => return faulted(error),
        };
    }
    let interrupted_meta = engine.in_flight.as_ref().map(|cursor| cursor.meta);
    if !ends_game
        && let Some(outcome) = super::resolution_evaluation::concede(engine, meta, &events)
    {
        if !matches!(
            outcome,
            MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
        ) {
            retire_interrupted_choice(engine, interrupted_meta);
        }
        return outcome;
    }
    let resolution = if ends_game {
        None
    } else {
        match resolution::prepare(engine, meta, &events) {
            Ok(plan) => plan,
            Err(error) => return faulted(error),
        }
    };
    let opening = super::turn::in_opening_setup(&engine.state);
    let reask = (!ends_game && resolution.is_none())
        .then(|| chooser::interrupted(engine, meta.player))
        .flatten();
    let redirect = (!ends_game && resolution.is_none())
        .then(|| {
            super::commander_redirect::interrupted(engine)
                .or_else(|| super::life_replacement::interrupted(engine))
        })
        .flatten();
    if engine.in_flight.is_some()
        && redirect.is_none()
        && !ends_game
        && resolution.is_none()
        && reask.is_none()
        && !rebuildable_committed_choice(engine, opening)
        && !departing_uncommitted_action(engine, meta.player)
        && !asked_as_a_card_returns(engine, meta.player)
        && !departing_spell_question(engine, meta.player)
    {
        return rejected(CommandRejection::DecisionPending);
    }
    let interrupted = engine.in_flight.take();
    let outcome = if let Some(resolution) = resolution {
        resolution.commit(engine, meta)
    } else if leaves_blocks_unmade(engine, meta.player) {
        engine.end_block_declaration(meta, RulesSource::Rule(RULE), events)
    } else if opening {
        engine.commit_opening_hand(meta, RulesSource::Rule(RULE), events)
    } else {
        engine.commit(meta, RulesSource::Rule(RULE), events)
    };
    if matches!(outcome, MagicOutcome::Faulted(_)) {
        engine.in_flight = interrupted;
        return outcome;
    }
    if let Some(reask) = reask {
        chooser::ask_again(engine, reask, outcome)
    } else if let Some(redirect) = redirect {
        let outcome = super::commander_redirect::resolve_again(engine, redirect, outcome);
        // The resolving object left with the player, so no question is open.
        if engine.in_flight.is_none() {
            retire_interrupted_choice(engine, interrupted_meta);
        }
        outcome
    } else {
        retire_interrupted_choice(engine, interrupted_meta);
        outcome
    }
}

/// Whether the declare blockers step waits for this player and no other, so
/// their concession ends the declaration (rules 509.1 and 800.4a).
fn leaves_blocks_unmade(engine: &MagicEngine, player: vizier_core::PlayerId) -> bool {
    let flow = engine.active_flow();
    flow.turn.step == Some(crate::state::StepKind::DeclareBlockers)
        && engine.in_flight.is_none()
        && flow.combat.as_ref().is_some_and(|combat| {
            combat.stage == crate::state::CombatStage::AttackersDeclared
                && engine.blocks_awaited(combat, None)
                && !engine.blocks_awaited(combat, Some(player))
        })
}

fn retire_interrupted_choice(engine: &mut MagicEngine, meta: Option<MagicCommandMeta>) {
    if let Some(meta) = meta
        && let Some(stored) = engine.idempotency.get_mut(&(meta.actor, meta.command_id))
        && is_uncommitted_choice(&stored.outcome)
    {
        stored.outcome = MagicOutcome::DecisionAborted;
    }
}

fn rebuildable_committed_choice(engine: &MagicEngine, opening: bool) -> bool {
    use super::in_flight::InFlightSubject;
    let Some(cursor) = engine.in_flight.as_ref() else {
        return false;
    };
    // A trigger is on the stack before its targets are chosen, so a choice
    // that holds no target yet loses nothing when it is asked again, of the
    // controller or of the player who takes the place of one who left.
    if matches!(cursor.subject, InFlightSubject::ResolutionAbility(_))
        && engine.is_pending_trigger_target(cursor.subject)
        && matches!(
            &cursor.stage,
            super::in_flight::InFlightStage::Targets { choices, .. }
            | super::in_flight::InFlightStage::PlayerChoice {
                purpose: super::in_flight::PlayerChoicePurpose::TargetChooser(choices),
                ..
            } if choices.target_groups.is_empty()
        )
    {
        return true;
    }
    let rebuildable = match cursor.subject {
        InFlightSubject::OpeningHand => opening,
        InFlightSubject::TriggerPlacement(_) => true,
        // No legend action has happened yet. A changed battlefield invalidates
        // that batch's fence; the next boundary derives the remaining choices.
        InFlightSubject::TurnBoundary => matches!(
            cursor.stage,
            super::in_flight::InFlightStage::ObjectChoice { .. }
                | super::in_flight::InFlightStage::PlayerChoice { .. }
                | super::in_flight::InFlightStage::ObjectGroupChoice {
                    kind: super::ObjectGroupChoiceKind::MiracleReveal
                        | super::ObjectGroupChoiceKind::FaceUpHost,
                    ..
                }
        ),
        _ => false,
    };
    // These choices derive from committed player/trigger state. Rebuild them
    // after cleanup without discarding declarations or earlier players' orders.
    rebuildable
        && engine
            .idempotency
            .get(&(cursor.meta.actor, cursor.meta.command_id))
            .is_some_and(|stored| {
                matches!(stored.outcome, MagicOutcome::Committed(_))
                    || (cursor.subject == InFlightSubject::TurnBoundary
                        && matches!(
                            stored.outcome,
                            MagicOutcome::SuspendedObjectChoice(_)
                                | MagicOutcome::SuspendedObjectGroup(_)
                                | MagicOutcome::Suspended(_)
                        ))
            })
}

fn departing_uncommitted_action(engine: &MagicEngine, player: vizier_core::PlayerId) -> bool {
    use super::in_flight::InFlightSubject;
    let Some(cursor) = engine.in_flight.as_ref() else {
        return false;
    };
    cursor.meta.player == player
        && matches!(
            cursor.subject,
            InFlightSubject::Cast(_)
                | InFlightSubject::ActivatedAbility(_)
                | InFlightSubject::SpecialAction(_)
                // Nothing of the land play happened yet either.
                | InFlightSubject::PlayLand(_)
        )
        && engine
            .idempotency
            .get(&(cursor.meta.actor, cursor.meta.command_id))
            .is_some_and(|stored| {
                matches!(
                    stored.command,
                    super::MagicCommand::CastSpell { .. }
                        | super::MagicCommand::ActivateAbility { .. }
                        | super::MagicCommand::ActivateManaAbility { .. }
                        | super::MagicCommand::TakeSpecialAction { .. }
                        | super::MagicCommand::PlayLand { .. }
                ) && is_uncommitted_choice(&stored.outcome)
            })
}

/// A card that returns from exile asks this player. The return reads only
/// public state, so the boundary after the departure asks the other players
/// again, without the cards that left (rules 610.3c and 800.4a).
fn asked_as_a_card_returns(engine: &MagicEngine, player: vizier_core::PlayerId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(
            cursor.subject,
            super::in_flight::InFlightSubject::ReturnEntry(_)
        ) && cursor.decision_player == player
    })
}

/// The number that a resolving permanent spell asks for as it would enter.
/// The spell leaves with its controller, so nothing of it happens (rule
/// 800.4a).
fn departing_spell_question(engine: &MagicEngine, player: vizier_core::PlayerId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        let super::in_flight::InFlightSubject::ResolutionSpell(object) = cursor.subject else {
            return false;
        };
        cursor.evaluation.is_none()
            && matches!(
                cursor.stage,
                super::in_flight::InFlightStage::Variables { .. }
            )
            && engine.rules_query().controller(object) == Some(player)
    })
}

fn departure_plan(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    announced: Option<(MagicEventKind, ZoneChangeRequest)>,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let mut transaction = EventTransaction::new(
        &mut engine.state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut events = Vec::new();
    if let Some((face, request)) = announced {
        super::opening_hands::stage(&mut transaction, &mut events, face, RULE)?;
        let context = ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        };
        let batch = propose_zone_changes(transaction.state(), &context, &[request])
            .map_err(|_| EngineFault::ZoneChange)?;
        super::opening_hands::stage(
            &mut transaction,
            &mut events,
            MagicEventKind::ZoneChanged(batch),
            RULE,
        )?;
    }
    let event = MagicEventKind::ParticipationChanged {
        game: transaction.state().active_game_id(),
        player: meta.player,
        before: PlayerParticipation::Playing,
        after: PlayerParticipation::Conceded {
            event: transaction.state().next_event,
        },
    };
    super::opening_hands::stage(&mut transaction, &mut events, event, RULE)?;
    events.extend(super::state_based::departure_mutations(
        transaction.state(),
        &engine.pack,
        &engine.characteristic_rules,
    )?);
    Ok(events)
}

fn is_uncommitted_choice(outcome: &MagicOutcome) -> bool {
    match outcome {
        MagicOutcome::Rejected(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Committed(_)
        | MagicOutcome::Faulted(_) => false,
        MagicOutcome::SuspendedModes(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedPayment(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::SuspendedDiscardPlacement(_) => true,
    }
}
