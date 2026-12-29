//! CSP Darien's damage-triggered optional Soldiers across recipient roots.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
    Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DARIEN: &str = "d05336cb-6157-47e7-942f-43becd67a5bf";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn fixture(controller: PlayerId, private_card: &str) -> MagicEngine {
    fixture_with_spell_mana(controller, private_card, false)
}

fn fixture_with_spell_mana(
    controller: PlayerId,
    private_card: &str,
    spell_mana: bool,
) -> MagicEngine {
    let pack = wire_pack(include_str!("darien_king_of_kjeldor-sources.jsonl"));
    let mut rows = vec![
        (DARIEN, controller, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (GIANT, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (private_card, B, ZoneKind::Hand),
    ];
    if spell_mana {
        rows.push((MOUNTAIN, A, ZoneKind::Battlefield));
        rows.push((MOUNTAIN, A, ZoneKind::Hand));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            5,
        ));
    }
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
        MatchId([239; 16]),
        [239; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

// The helper wire-round-trips the view and supplies audit hypotheses for hidden
// hands and libraries; no hypothesis is made visible to the recipient.
fn private_root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        assert!(!graph.recipient_hand.is_empty());
        assert!(graph.visible_other_hands.is_empty());
    })
    .expect("independent serialized recipient root")
}

fn paused_root(game: &MagicEngine, viewer: PlayerId) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        assert!(graph.pending);
        let control = graph
            .decision_control
            .expect("public optional decision control");
        assert_eq!(control.subject, B);
        assert_eq!(control.authority, B);
        assert!(graph.visible_other_hands.is_empty());
    })
    .expect("independent root at optional resolution")
}

fn stack_len(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn life(game: &MagicEngine, player: PlayerId) -> i64 {
    game.state().root_instance().players[&player].life.get()
}

fn assert_result(game: &MagicEngine, life_b: i64, expected_soldiers: usize) {
    assert_eq!(life(game, A), 20);
    assert_eq!(life(game, B), life_b);
    let flow = game.state().active_flow_context().unwrap();
    let tokens: Vec<_> = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .filter_map(|id| {
            flow.objects()
                .find(|(object, state)| object == id && state.is_token())
        })
        .collect();
    assert_eq!(tokens.len(), expected_soldiers);
    let soldier = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Soldier")
        .unwrap();
    let creature = game
        .card_pack()
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    for (id, state) in tokens {
        assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.tapped));
        let c = game.current_characteristics(id).unwrap();
        assert_eq!(c.controller, Some(B));
        assert_eq!(c.power.unwrap().get(), 1);
        assert_eq!(c.toughness.unwrap().get(), 1);
        assert_eq!(
            c.colors,
            vizier_content_magic::ColorSet::from_bits(1).unwrap()
        );
        assert!(c.type_line.card_types.contains(&creature));
        assert!(c.type_line.subtypes.contains(&soldier));
    }
}

fn combat(game: &mut MagicEngine, id: &mut u64, simultaneous: bool) {
    let expected_life = life(game, B) - if simultaneous { 5 } else { 2 };
    for _ in 0..60 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    let attackers = [BEAR, GIANT].map(|name| object_in(game, None, ZoneKind::Battlefield, name));
    let selected = if simultaneous {
        attackers.to_vec()
    } else {
        vec![attackers[0]]
    };
    assert!(matches!(
        issued(
            game,
            id,
            A,
            &MagicCommand::DeclareAttackers {
                attackers: selected,
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..30 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            break;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    assert!(matches!(
        issued(
            game,
            id,
            B,
            &MagicCommand::DeclareBlockers { blocks: vec![] }
        ),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..30 {
        if life(game, B) == expected_life {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat damage not reached");
}

fn wait_for_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..10 {
        if game.pending_object_choice_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "optional resolution: {outcome:?}"
        );
    }
    panic!("Darien optional resolution was not offered");
}

fn answer(game: &mut MagicEngine, accept: bool) {
    let choice = game
        .pending_object_choice_decision()
        .expect("restored optional decision");
    assert_eq!(choice.player, B);
    assert_eq!(choice.authority, B);
    assert!(game.offers_optional_resolution(choice.source));
    assert_eq!(choice.candidates.as_slice(), &[choice.source]);
    let command = if accept {
        choice.choose(choice.source).unwrap()
    } else {
        choice.cancel()
    };
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(A, 7),
            A,
            &command
        )
        .is_err()
    );
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, B, &command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "optional answer: {outcome:?}"
    );
}

#[test]
fn printed_darien_simultaneous_damage_optional_resolution_recipient_roots() {
    let initial = fixture(B, MOUNTAIN);
    for simultaneous in [false, true] {
        let expected_life = if simultaneous { 15 } else { 18 };
        let amount = if simultaneous { 5 } else { 2 };
        for first_viewer in [A, B] {
            let mut game = private_root(&initial, first_viewer);
            let mut id = 1000;
            combat(&mut game, &mut id, simultaneous);
            assert_eq!(
                stack_len(&game),
                1,
                "one damage event for the recipient creates one trigger"
            );
            assert_result(&game, expected_life, 0);
            for stack_viewer in [A, B] {
                let mut stack = private_root(&game, stack_viewer);
                assert_eq!(stack_len(&stack), 1);
                let mut id = 2000;
                wait_for_choice(&mut stack, &mut id);
                for paused_viewer in [A, B] {
                    for accept in [false, true] {
                        let mut resumed = paused_root(&stack, paused_viewer);
                        answer(&mut resumed, accept);
                        assert_eq!(stack_len(&resumed), 0);
                        assert_result(&resumed, expected_life, if accept { amount } else { 0 });
                        for final_viewer in [A, B] {
                            let done = private_root(&resumed, final_viewer);
                            assert_result(&done, expected_life, if accept { amount } else { 0 });
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn printed_darien_opponent_damage_is_not_controller_damage() {
    let initial = fixture(A, MOUNTAIN);
    for viewer in [A, B] {
        let mut game = private_root(&initial, viewer);
        let mut id = 3000;
        combat(&mut game, &mut id, true);
        assert_eq!(stack_len(&game), 0);
        assert!(game.pending_object_choice_decision().is_none());
        assert_result(&game, 15, 0);
        for observer in [A, B] {
            assert_result(&private_root(&game, observer), 15, 0);
        }
    }
}

#[test]
fn printed_darien_hidden_hand_twins_remain_private_through_continuation() {
    let mut games = [fixture(B, MOUNTAIN), fixture(B, GIANT)];
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
    for game in &mut games {
        let mut id = 4000;
        combat(game, &mut id, true);
    }
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
    for game in &mut games {
        let mut id = 5000;
        wait_for_choice(game, &mut id);
    }
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
    for game in &mut games {
        answer(game, true);
        assert_result(game, 15, 5);
    }
    assert_eq!(
        games[0].semantic_reference_graph(A).unwrap(),
        games[1].semantic_reference_graph(A).unwrap()
    );
}

fn assert_captured_amount(game: &MagicEngine, expected: i64) {
    let flow = game.state().active_flow_context().unwrap();
    let stack = flow
        .objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap();
    let [object] = stack else {
        panic!("one triggered ability")
    };
    let row = flow.objects().find(|(id, _)| id == object).unwrap().1;
    let ObjectRole::StackAbility(ability) = &row.role else {
        panic!("trigger on stack")
    };
    assert_eq!(ability.controller, B);
    assert!(
        matches!(ability.captured.as_slice(), [vizier_magic_wire::state::TypedValue::Integer(n)] if n.get() == expected)
    );
}

fn cast_paid_shock(game: &mut MagicEngine, id: &mut u64) {
    let land = object_in(game, None, ZoneKind::Battlefield, MOUNTAIN);
    let mana = MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: land,
            ability_ordinal: 0,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        },
    };
    assert!(matches!(
        issued(game, id, A, &mana),
        MagicOutcome::Committed(_)
    ));
    let shock = object_in(game, Some(A), ZoneKind::Hand, SHOCK);
    let cast = issued(game, id, A, &MagicCommand::CastSpell { object: shock });
    assert!(
        matches!(cast, MagicOutcome::Suspended(_)),
        "target choice {cast:?}"
    );
    let target = game.pending_target_decision().expect("Shock target");
    assert_eq!(target.authority, A);
    let command = target
        .choose_single(Target::Player(B))
        .expect("opponent is legal");
    *id = game.pending_command_id().unwrap().0;
    let payment = issued(game, id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = payment else {
        panic!("payment choice {payment:?}")
    };
    let pending = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, pending),
        MagicOutcome::Committed(_)
    ));
    *id = pending.0 + 1;
    object_in(game, None, ZoneKind::Stack, SHOCK);
}

#[test]
fn printed_darien_distinct_damage_events_keep_their_own_amounts_and_choices() {
    let initial = fixture_with_spell_mana(B, MOUNTAIN, true);
    for viewer in [A, B] {
        for first_accept in [false, true] {
            for second_accept in [false, true] {
                let mut game = private_root(&initial, viewer);
                let mut id = 10000 + u64::from(viewer.0) * 100;
                cast_paid_shock(&mut game, &mut id);
                let mut game = private_root(&game, viewer);
                assert!(matches!(
                    pass(&mut game, &mut id),
                    MagicOutcome::Committed(_)
                ));
                assert!(matches!(
                    pass(&mut game, &mut id),
                    MagicOutcome::Committed(_)
                ));
                assert_eq!(life(&game, B), 18);
                object_in(&game, Some(A), ZoneKind::Graveyard, SHOCK);
                assert_captured_amount(&game, 2);
                let mut game = private_root(&game, viewer);
                assert_captured_amount(&game, 2);
                wait_for_choice(&mut game, &mut id);
                let mut game = paused_root(&game, viewer);
                let next_id = game.pending_command_id().unwrap().0 + 1;
                answer(&mut game, first_accept);
                id = next_id;
                assert_result(&game, 18, if first_accept { 2 } else { 0 });
                combat(&mut game, &mut id, true);
                assert_eq!(life(&game, B), 13);
                assert_captured_amount(&game, 5);
                let mut game = private_root(&game, viewer);
                assert_captured_amount(&game, 5);
                wait_for_choice(&mut game, &mut id);
                let mut game = paused_root(&game, viewer);
                answer(&mut game, second_accept);
                let total = usize::from(first_accept) * 2 + usize::from(second_accept) * 5;
                assert_result(&game, 13, total);
                assert_eq!(stack_len(&game), 0);
                let restored = private_root(&game, viewer);
                assert_result(&restored, 13, total);
            }
        }
    }
}
