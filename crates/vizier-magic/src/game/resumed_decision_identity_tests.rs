use super::*;
use crate::game::StoredOutcome;
use crate::game::in_flight::InFlightAction;
use crate::game::test_support::engine_with_decks;

fn meta(engine: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(7),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    }
}

fn stored(meta: MagicCommandMeta) -> StoredOutcome {
    StoredOutcome {
        meta,
        command: MagicCommand::PassPriority,
        resumes: Vec::new(),
        outcome: MagicOutcome::DecisionAborted,
    }
}

/// Player two's pass began a transaction, player one answered a payment
/// inside it, and the payment raised player two's triggers. The order
/// decision was opened under player one's identity, which names no stored
/// command, so every order player two gave was refused as
/// `NoPendingCommand`.
#[test]
fn a_decision_an_answer_opens_is_filed_under_the_command_it_resumed() {
    let mut engine = engine_with_decks(MatchId(*b"resumed-identity"), &[FOREST; 40], &[FOREST; 40]);
    let root = meta(&engine, PlayerId(2));
    let answer = meta(&engine, PlayerId(1));
    let key = (root.actor, root.command_id);
    engine.idempotency.insert(key, stored(root));
    engine.in_flight = Some(
        InFlightAction::for_trigger_order(&engine.state, answer, PlayerId(2), Vec::new())
            .expect("order cursor"),
    );
    engine.record_resumed_outcome(
        key,
        answer,
        MagicCommand::PassPriority,
        MagicOutcome::DecisionAborted,
    );

    let cursor = engine.in_flight.as_ref().expect("order cursor");
    assert_eq!(
        (cursor.meta.actor, cursor.meta.player),
        (root.actor, root.player)
    );
    let order = MagicCommand::ChooseTriggerOrder {
        decision_id: cursor.decision,
        decision_revision: cursor.decision_revision,
        order: Vec::new(),
    };
    let reply = MagicCommandMeta {
        base_revision: cursor.meta.base_revision,
        ..root
    };
    let (found, _) = engine
        .stored_resume(reply, &order)
        .expect("the order resumes the stored command");
    assert_eq!(found, key);
}

/// A decision already filed under a stored command keeps its identity.
#[test]
fn a_decision_filed_under_a_stored_command_is_left_alone() {
    crate::game::in_flight::kicker_tests::assert_kicker_election_updates_the_pending_decision_and_fence();
    let mut engine = engine_with_decks(MatchId(*b"resumed-identity"), &[FOREST; 40], &[FOREST; 40]);
    let root = meta(&engine, PlayerId(2));
    let other = MagicCommandMeta {
        command_id: ClientCommandId(8),
        ..meta(&engine, PlayerId(1))
    };
    engine
        .idempotency
        .insert((root.actor, root.command_id), stored(root));
    engine
        .idempotency
        .insert((other.actor, other.command_id), stored(other));
    engine.in_flight = Some(
        InFlightAction::for_trigger_order(&engine.state, other, PlayerId(1), Vec::new())
            .expect("order cursor"),
    );
    engine.record_resumed_outcome(
        (root.actor, root.command_id),
        root,
        MagicCommand::PassPriority,
        MagicOutcome::DecisionAborted,
    );
    let cursor = engine.in_flight.as_ref().expect("order cursor");
    assert_eq!(
        (cursor.meta.actor, cursor.meta.command_id),
        (other.actor, other.command_id)
    );
}
