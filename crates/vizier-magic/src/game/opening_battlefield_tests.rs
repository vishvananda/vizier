//! Focused rule, checkpoint and privacy tests for pregame placement.
use super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::{
    CardPack, CommandOrigin,
    state::{OpeningHandStatus, PriorityState, ZoneKind},
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009802","name":"Generic Opening Subject","layout":"normal","mana_cost":"{4}","type_line":"Enchantment","oracle_text":"If this card is in your opening hand, you may begin the game with it on the battlefield."}"#;
fn setup() -> MagicEngine {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let card = pack.id_for_name("Generic Opening Subject").unwrap();
    MagicEngine::new_complete_match(
        MatchId([81; 16]),
        [82; 32],
        pack,
        [(A, vec![card; 12]), (B, vec![card; 12])],
        2,
    )
    .unwrap()
}
fn meta(engine: &MagicEngine, player: PlayerId, id: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}
fn keep(engine: &mut MagicEngine, player: PlayerId) {
    let outcome = engine.submit(
        meta(engine, player, engine.state.revision.0 + 1),
        MagicCommand::KeepOpeningHand,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
fn choose(engine: &mut MagicEngine, count: usize) -> (MagicCommandMeta, MagicCommand) {
    let pending = engine.pending_object_group_decision().unwrap();
    let mut answer = meta(
        engine,
        pending.player,
        engine.in_flight.as_ref().unwrap().meta.command_id.0,
    );
    answer.base_revision = engine.in_flight.as_ref().unwrap().meta.base_revision;
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        objects: pending.candidates[..count].to_vec(),
    };
    let outcome = engine.submit(answer, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    (answer, command)
}
fn restore(engine: &MagicEngine) -> MagicEngine {
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    restored
}
pub(in crate::game) fn placement_waits_for_keeps_is_optional_and_resumes_after_checkpoint() {
    let mut engine = setup();
    keep(&mut engine, A);
    assert!(engine.pending_object_group_decision().is_none());
    keep(&mut engine, B);
    let pending = engine.pending_object_group_decision().unwrap();
    assert_eq!(pending.player, A);
    assert_eq!((pending.minimum, pending.maximum), (0, 2));
    assert_eq!(
        engine
            .project(A)
            .object_group
            .as_ref()
            .unwrap()
            .candidates
            .len(),
        2
    );
    assert!(engine.project(B).object_group.is_none());
    engine = restore(&engine);
    let (answer, command) = choose(&mut engine, 1);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .len(),
        1
    );
    assert_eq!(engine.pending_object_group_decision().unwrap().player, B);
    let record = engine.serialization_record();
    assert!(matches!(
        engine.submit(answer, command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(engine.serialization_record(), record);
    engine = restore(&engine);
    choose(&mut engine, 0);
    assert!(engine.pending_object_group_decision().is_none());
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Window { holder: A, .. }
    ));
    assert_eq!(
        engine.active_game().players[&A].opening_hand.status,
        OpeningHandStatus::PregameFinished
    );
    assert_eq!(
        engine.active_game().players[&B].opening_hand.status,
        OpeningHandStatus::PregameFinished
    );
    let record = engine.serialization_record();
    assert_eq!(
        MagicEngine::production_replay(record.initial_state, &record.batches).unwrap(),
        *engine.state()
    );
    restore(&engine);
}
pub(in crate::game) fn multiple_selected_cards_move_and_invalid_or_stale_choices_preserve_pending()
{
    let mut engine = setup();
    keep(&mut engine, A);
    keep(&mut engine, B);
    let pending = engine.pending_object_group_decision().unwrap();
    let mut answer = meta(
        &engine,
        A,
        engine.in_flight.as_ref().unwrap().meta.command_id.0,
    );
    answer.base_revision = engine.in_flight.as_ref().unwrap().meta.base_revision;
    let before = engine.serialization_record();
    for objects in [
        vec![pending.candidates[0]; 2],
        vec![engine.objects_in(engine.location(ZoneKind::Hand, Some(B)))[0]],
    ] {
        assert!(matches!(
            engine.submit(
                answer,
                MagicCommand::ChooseObjectGroup {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    objects
                }
            ),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(engine.serialization_record(), before);
    }
    choose(&mut engine, 2);
    choose(&mut engine, 2);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        4
    );
    let outcome = engine.submit(meta(&engine, A, 999), MagicCommand::KeepOpeningHand);
    assert!(matches!(outcome, MagicOutcome::Rejected(_)));
    assert!(super::opening_battlefield::current_choice(&engine.state, &engine.pack).is_none());
}
