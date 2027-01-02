//! Rebuild from primitive events. Ignore both fact vectors of every recorded
//! history marker and synthesize the marker through the shared primitive fold.

use std::collections::BTreeMap;

use super::super::test_support::{BEARS, CARDS, declare_attack, setup_battlefield_with_pack};
use super::*;
use crate::game::evaluator::RuntimeQueries;
use crate::state::{
    EventTransaction, HistoryObservation, HistoryObservationKind, MagicEventKind, MagicState,
    ObjectReference, RulesHistory, ZoneKind,
};

#[path = "turn_history_recipient_replay_tests.rs"]
mod recipient_fold;
#[path = "turn_history_fold_tests.rs"]
mod scoped_fold;

fn fold_departures(
    state: &MagicState,
    kind: &MagicEventKind,
    histories: &mut BTreeMap<crate::state::GameInstanceId, RulesHistory>,
    scoped: &mut scoped_fold::ScopedHistory,
) {
    let (MagicEventKind::ZoneChanged(batch) | MagicEventKind::CardsDrawn { cards: batch, .. }) =
        kind
    else {
        return;
    };
    for transition in &batch.transitions {
        let game = transition.last_known.game;
        let context = state
            .active_or_enclosing_flow(game)
            .expect("flow of departure");
        let observation = HistoryObservation {
            flow: context.address().flow,
            turn: context.flow().turn.turn,
            kind: HistoryObservationKind::Departed {
                old: ObjectReference::Live(transition.old_object),
                snapshot: ObjectReference::LastKnown(transition.last_known.id),
            },
        };
        scoped.observe(&observation);
        histories
            .get_mut(&game)
            .expect("history baseline")
            .observe(&observation)
            .expect("primitive departure");
    }
}

fn assert_primitive_replay(engine: &MagicEngine, baseline: &MagicState) {
    let mut replay = baseline.clone();
    let game = replay.active_game_id();
    assert!(
        replay
            .instances
            .get(game)
            .expect("baseline game")
            .rules_history
            .facts
            .is_empty(),
        "this fixture must start without copied derived facts"
    );
    let mut histories = BTreeMap::from([(game, RulesHistory::default())]);
    let mut scoped = scoped_fold::ScopedHistory::new(baseline);
    let mut recipients = [PlayerId(1), PlayerId(2)]
        .map(|viewer| recipient_fold::RecipientReplay::new(engine, baseline, viewer));
    let mut checked_markers = 0;
    for batch in &engine.batches {
        for recipient in &mut recipients {
            recipient.capture_batch(batch);
        }
        let mut transaction = EventTransaction::new(&mut replay, batch.events.len() * 3 + 1);
        let mut captured = BTreeMap::new();
        for (index, original) in batch.events.iter().enumerate() {
            if let MagicEventKind::RulesHistoryChanged { game, .. }
            | MagicEventKind::RulesHistoryAppended { game, .. } = original.kind
            {
                for recipient in &mut recipients {
                    recipient.capture(transaction.state(), &batch.events, index);
                }
                let source = crate::game::rules_history_source_event::source_for_marker(
                    (
                        transaction.state(),
                        engine.card_pack(),
                        &engine.characteristic_rules,
                    ),
                    &batch.events,
                    index,
                )
                .expect("history source ancestry");
                let observations = captured.entry(source.sequence).or_insert_with(|| {
                    crate::game::turn_history::observations(
                        transaction.state(),
                        engine.card_pack(),
                        &engine.characteristic_rules,
                        &source.kind,
                    )
                    .expect("post-consequence event-time evidence")
                });
                let game_observations = observations.get(&game).expect("history source game");
                let current = &transaction
                    .state()
                    .instances
                    .get(game)
                    .expect("game")
                    .rules_history;
                let planned = current
                    .plan_append(game_observations)
                    .expect("primitive history append plan");
                for observation in game_observations {
                    scoped.observe(observation);
                    histories
                        .get_mut(&game)
                        .expect("history baseline")
                        .observe(observation)
                        .expect("primitive history fold");
                }
                // Deliberately do not inspect either recorded fact vector.
                let kind = match planned {
                    Some(added) => MagicEventKind::RulesHistoryAppended { game, added },
                    None => MagicEventKind::RulesHistoryChanged {
                        game,
                        before: current.clone(),
                        after: histories[&game].clone(),
                    },
                };
                let rebuilt = crate::state::CommittedEvent {
                    sequence: original.sequence,
                    provenance: original.provenance.clone(),
                    visibility: original.visibility.clone(),
                    kind,
                };
                transaction
                    .stage(&rebuilt)
                    .expect("reconstructed history marker");
                checked_markers += 1;
                continue;
            }
            transaction.stage(original).expect("primitive event replay");
            for recipient in &mut recipients {
                recipient.capture(transaction.state(), &batch.events, index);
            }
            fold_departures(
                transaction.state(),
                &original.kind,
                &mut histories,
                &mut scoped,
            );
        }
        transaction.commit().expect("reconstructed committed state");
        scoped.commit(&histories[&game]);
        for recipient in &mut recipients {
            recipient.commit(&replay, &histories[&game]);
        }
        assert_eq!(
            histories[&game].facts,
            replay
                .instances
                .get(game)
                .expect("game")
                .rules_history
                .facts,
            "fold parity at command {:?}",
            batch.command
        );
        assert_eq!(
            replay.canonical_hash(),
            batch.state_hash,
            "full state parity without original summary at command {:?}",
            batch.command
        );
    }
    assert!(
        checked_markers > 0,
        "the fixture must exercise derived state"
    );
    assert_eq!(
        histories[&game],
        engine.state.active_instance().rules_history
    );
}

#[test]
fn primitive_combat_death_draw_and_turn_history_rebuilds_full_committed_state() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let (mut engine, baseline, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId(*b"hist-rebuild-001"), pack, &[BEARS], &[BEARS]);
    declare_attack(&mut engine, &mut driver, first[0]);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker: second[0],
                attacker: first[0],
            }],
        },
    );
    while engine.rules_query().creatures_died_this_turn() != Some(2) {
        driver.pass_window(&mut engine);
    }
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert_primitive_replay(&engine, &baseline);
}

const ARTIFACT: &str = "f407781e-90fd-4780-bdea-9405e3b39cd0";
const ARTIFACT_CARD: &str = r#"{"oracle_id":"f407781e-90fd-4780-bdea-9405e3b39cd0","name":"Obsianus Golem","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"4","toughness":"6","keywords":[],"colors":[]}"#;

#[test]
fn primitive_artifact_damage_keeps_event_time_types_after_its_source_leaves() {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{ARTIFACT_CARD}")).expect("pack");
    let (mut engine, baseline, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"hist-rebuild-002"), pack, &[ARTIFACT], &[]);
    let source = first[0];
    declare_attack(&mut engine, &mut driver, source);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    while engine.player(PlayerId(2)).expect("player").life.get() == 20 {
        driver.pass_window(&mut engine);
    }
    super::super::test_support::move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        crate::state::ObjectRole::ZoneCard,
        driver.next_command,
    );
    assert_primitive_replay(&engine, &baseline);
    assert!(
        engine
            .state
            .active_instance()
            .rules_history
            .facts
            .iter()
            .any(|fact| matches!(fact.kind,
                crate::state::HistoryFactKind::Damage {
                    source: Some(crate::state::ObjectReference::LastKnown(known)), source_types, ..
                }
                if source_types & vizier_content_magic::PermanentType::Artifact.runtime_bit() != 0
                    && engine.state.last_known.get(known).is_some_and(|snapshot| snapshot.object.id == source)
            ))
    );
}

const TAP_OWNER: &str = "00000000-0000-4000-8000-000000000712";
const TAP_BODY: &str = "00000000-0000-4000-8000-000000000714";
const TAP_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000712","name":"Tap owner","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"{0}, Tap two untapped white creatures you control: You gain 3 life."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000714","name":"Body","layout":"normal","mana_cost":"{W}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}"#,
);

#[test]
fn primitive_ability_tap_costs_and_departures_rebuild_for_both_recipients() {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{TAP_CARDS}")).unwrap();
    let (mut engine, baseline, mut driver, first, _) = setup_battlefield_with_pack(
        MatchId(*b"hist-rebuild-003"),
        pack,
        &[TAP_OWNER, TAP_BODY, TAP_BODY],
        &[],
    );
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: first[0],
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: vec![first[1], first[2]],
                ..Default::default()
            }),
        },
    );
    assert_eq!(
        engine
            .active_game()
            .rules_history
            .facts
            .iter()
            .filter(|fact| matches!(
                fact.kind,
                crate::state::HistoryFactKind::TappedForAbility { .. }
            ))
            .count(),
        2
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("public committed counted-tap selection for both seats");
        assert_eq!(graph.stack.last().unwrap().references.ordered.len(), 2);
    }
    driver.resolve(&mut engine);
    for source in [first[1], first[0]] {
        super::super::test_support::move_to_zone(
            &mut engine,
            source,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            crate::state::ObjectRole::ZoneCard,
            driver.next_command,
        );
        driver.next_command += 1;
    }
    assert_primitive_replay(&engine, &baseline);
}
