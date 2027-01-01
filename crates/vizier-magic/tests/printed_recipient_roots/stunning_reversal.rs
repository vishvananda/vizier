//! Next-loss effects, order decisions and hidden draws in independent roots.

use crate::common::{advance_quietly, issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    EffectKind, EndReason, MagicEventKind, PendingTriggerOrigin, PlayerParticipation,
    PriorityState, RulesSource, ZoneKind,
};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("stunning_reversal.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const REVERSAL: &str = "3db00947-d568-45d7-82cd-b54b4fcb1312";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture(copies: usize, library: usize) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![(FOREST, A, ZoneKind::Hand), (SWAMP, B, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((REVERSAL, A, ZoneKind::Hand), copies));
    rows.extend(std::iter::repeat_n((BOLT, B, ZoneKind::Hand), 2));
    rows.extend(std::iter::repeat_n(
        (SWAMP, A, ZoneKind::Battlefield),
        4 * copies,
    ));
    rows.extend(std::iter::repeat_n((MOUNTAIN, B, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), library));
    rows.extend(std::iter::repeat_n((MOUNTAIN, B, ZoneKind::Library), 2));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([109; 16]),
        [109; 32],
        pack,
        &PuzzleSetup {
            life: [2, 20],
            cards,
        },
    )
    .unwrap()
}

fn check_views(game: &MagicEngine, hand: usize, rules: usize) {
    for viewer in [A, B] {
        let copy = root_with_graph(game, viewer, |graph| {
            assert_eq!(
                graph.recipient_hand.len(),
                region(game, viewer, ZoneKind::Hand).len()
            );
            assert!(graph.visible_other_hands.is_empty());
            assert_eq!(graph.effects.len(), rules);
        })
        .unwrap();
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), hand);
        assert_eq!(copy.state().active_effects().count(), rules);
        assert_eq!(
            copy.state().active_instance().players[&A].life,
            game.state().active_instance().players[&A].life
        );
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str) {
    let (player, land, count) = if spell == REVERSAL {
        (A, SWAMP, 4)
    } else {
        let priority = &game.state().active_flow_context().unwrap().flow().priority;
        if matches!(priority, PriorityState::Window { holder: A, .. }) {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
        (B, MOUNTAIN, 1)
    };
    tap_mana(game, id, player, land, count);
    let object = object_in(game, Some(player), ZoneKind::Hand, spell);
    let mut outcome = issued(game, id, player, &MagicCommand::CastSpell { object });
    if let MagicOutcome::Suspended(choice) = &outcome {
        assert_eq!(spell, BOLT);
        let target = choice.choose_single(Target::Player(A)).unwrap();
        outcome = issued(game, id, player, &target);
    }
    if let MagicOutcome::SuspendedPayment(payment) = &outcome {
        let command = game.pending_command_id().unwrap();
        assert_eq!(command, ClientCommandId(*id));
        outcome = issued_payment(game, payment, command);
        *id += 1;
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn arm(game: &mut MagicEngine, id: &mut u64) {
    cast(game, id, REVERSAL);
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Stack, REVERSAL);
    }
    resolve(game, id);
    object_in(game, None, ZoneKind::Exile, REVERSAL);
    assert_eq!(game.state().active_instance().players[&A].life.get(), 2);
}

fn check_draw_before_life(game: &MagicEngine, count: usize) {
    let mut drawn = 0;
    let mut settled = false;
    for event in game.batches().iter().flat_map(|batch| &batch.events) {
        if let MagicEventKind::CardsDrawn {
            player: A, cards, ..
        } = &event.kind
        {
            assert!(!settled);
            drawn += cards.transitions.len();
        }
        if let MagicEventKind::LifeChanged {
            player: A, after, ..
        } = &event.kind
            && after.get() == 1
        {
            assert_eq!(drawn, count);
            settled = true;
        }
    }
    assert!(settled);
}

#[test]
fn one_loss_draws_seven_then_sets_life_in_both_roots() {
    let mut game = fixture(1, 8);
    let mut id = 1;
    check_views(&game, 2, 0);
    arm(&mut game, &mut id);
    check_views(&game, 1, 1);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut local = 100;
        cast(&mut copy, &mut local, BOLT);
        resolve(&mut copy, &mut local);
        check_draw_before_life(&copy, 7);
        assert_eq!(copy.state().active_instance().players[&A].life.get(), 1);
        assert_eq!(region(&copy, A, ZoneKind::Library).len(), 1);
        check_views(&copy, 8, 0);
        cast(&mut copy, &mut local, BOLT);
        resolve(&mut copy, &mut local);
        assert!(matches!(
            copy.state().active_instance().players[&A].participation,
            PlayerParticipation::Lost {
                reason: EndReason::LifeTotal,
                ..
            }
        ));
    }
    assert!(
        root_with_graph(&game, B, |graph| {
            graph.effects[0].controller = Some(B);
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, B, |graph| {
            graph.effects[0].captured.clear();
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, A, |graph| {
            let EffectKind::Query(rule) = &mut graph.effects[0].kind else {
                panic!("expected a pending loss rule")
            };
            rule.priority = 9;
        })
        .is_err()
    );
}

#[test]
fn competing_rules_retain_the_public_wait_and_consume_only_the_selected_source() {
    let mut game = fixture(2, 14);
    let mut id = 1;
    arm(&mut game, &mut id);
    arm(&mut game, &mut id);
    check_views(&game, 1, 2);
    cast(&mut game, &mut id, BOLT);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root_with_graph(&game, viewer, |graph| {
            let control = graph.decision_control.unwrap();
            assert_eq!((control.subject, control.authority), (A, A));
            assert_eq!(
                graph.pending_trigger_order.as_ref().unwrap().queued.len(),
                2
            );
            assert_eq!(graph.effects.len(), 2);
        })
        .unwrap();
        let choice = copy.pending_trigger_order_decision().unwrap();
        assert_eq!(choice.authority, A);
        let mut order = choice.candidates.clone();
        assert_eq!(order.len(), 2);
        assert!(choice.choose(vec![order[0], order[0]]).is_none());
        if viewer == A {
            order.reverse();
        }
        let queue = &copy
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .pending_triggers;
        let retained = queue.iter().find(|record| record.id == order[0]).unwrap();
        let PendingTriggerOrigin::Card { source, .. } = &retained.origin else {
            panic!("expected a public card source")
        };
        let retained = RulesSource::Object(source.clone());
        let command = choice.choose(order).unwrap();
        let mut local = copy.pending_command_id().unwrap().0;
        let outcome = issued(&mut copy, &mut local, A, &command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        check_views(&copy, 8, 1);
        assert_eq!(
            copy.state().active_effects().next().unwrap().1.source,
            retained
        );
        assert_eq!(region(&copy, A, ZoneKind::Library).len(), 7);
        assert_eq!(copy.state().active_instance().players[&A].life.get(), 1);
        cast(&mut copy, &mut local, BOLT);
        resolve(&mut copy, &mut local);
        check_views(&copy, 15, 0);
        assert_eq!(copy.state().active_instance().players[&A].life.get(), 1);
    }
    assert!(
        root_with_graph(&game, B, |graph| {
            graph.effects.pop();
        })
        .is_err()
    );
}

#[test]
fn short_library_loses_on_the_next_check_after_life_is_set() {
    let mut game = fixture(1, 3);
    let mut id = 1;
    arm(&mut game, &mut id);
    cast(&mut game, &mut id, BOLT);
    resolve(&mut game, &mut id);
    check_draw_before_life(&game, 3);
    assert_eq!(game.state().active_instance().players[&A].life.get(), 1);
    assert!(matches!(
        game.state().active_instance().players[&A].participation,
        PlayerParticipation::Lost {
            reason: EndReason::EmptyLibrary,
            ..
        }
    ));
}

#[test]
fn unused_rule_expires_before_the_opponents_turn() {
    let mut game = fixture(1, 8);
    let mut id = 1;
    arm(&mut game, &mut id);
    for _ in 0..64 {
        let flow = game.state().active_flow_context().unwrap().flow();
        if flow.turn.normal_turn_player == B
            && matches!(flow.priority, PriorityState::Window { holder: B, .. })
        {
            break;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .normal_turn_player,
        B
    );
    check_views(&game, 1, 0);
    cast(&mut game, &mut id, BOLT);
    resolve(&mut game, &mut id);
    assert!(matches!(
        game.state().active_instance().players[&A].participation,
        PlayerParticipation::Lost {
            reason: EndReason::LifeTotal,
            ..
        }
    ));
}
