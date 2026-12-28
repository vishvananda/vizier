//! Printed independent conditional effects through serialized recipient roots.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TIMELY: &str = "64f4f0ed-e924-459e-86a4-8202fae6ef3e";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(life: [i64; 2], creatures: [usize; 2], response: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("timely-sources.jsonl"));
    let mut rows = vec![(TIMELY, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 3));
    if response {
        rows.push((SWORDS, B, ZoneKind::Hand));
        rows.push((PLAINS, B, ZoneKind::Battlefield));
    }
    for (player, count) in [(A, creatures[0]), (B, creatures[1])] {
        rows.extend(std::iter::repeat_n(
            (BEAR, player, ZoneKind::Battlefield),
            count,
        ));
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([241; 16]),
        [241; 32],
        pack,
        &PuzzleSetup { life, cards },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn assert_result(game: &MagicEngine, life: i64, count: usize) {
    assert_eq!(game.state().root_instance().players[&A].life.get(), life);
    object_in(game, Some(A), ZoneKind::Graveyard, TIMELY);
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
    assert_eq!(tokens.len(), count);
    let soldier = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Soldier")
        .unwrap();
    for (id, state) in tokens {
        assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.tapped));
        let c = game.current_characteristics(id).unwrap();
        assert_eq!(c.controller, Some(A));
        assert_eq!(c.power.unwrap().get(), 1);
        assert_eq!(c.toughness.unwrap().get(), 1);
        assert!(c.type_line.subtypes.contains(&soldier));
    }
}

#[test]
fn printed_timely_independent_conditions_in_serialized_recipient_roots() {
    let cases = [
        ([18, 20], [0, 1], 24, 3),
        ([18, 20], [1, 0], 24, 0),
        ([20, 18], [0, 1], 20, 3),
        ([20, 20], [1, 1], 20, 0),
        ([20, 20], [0, 1], 20, 3),
        ([18, 20], [1, 1], 24, 0),
        ([20, 18], [1, 0], 20, 0),
    ];
    for (life, creatures, expected_life, expected_tokens) in cases {
        let (initial, _) = fixture(life, creatures, false);
        for viewer in [A, B] {
            view_roundtrip_and_root(&initial, viewer, "timely", "initial");
        }
        let mut caster = root(&initial, A).expect("caster's serialized initial root");
        let mut id = 1000;
        tap_mana(&mut caster, &mut id, A, PLAINS, 3);
        let spell = object_in(&caster, Some(A), ZoneKind::Hand, TIMELY);
        let cast = MagicCommand::CastSpell { object: spell };
        caster
            .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &cast)
            .expect("recipient binds the printed cast");
        let outcome = issued(&mut caster, &mut id, A, &cast);
        if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
            for viewer in [A, B] {
                view_roundtrip_and_root(&caster, viewer, "timely", "pending payment");
            }
            let mut payer = root(&caster, A).expect("serialized payer root");
            let pending = payer.pending_payment().unwrap();
            let mut pending_id = payer.pending_command_id().unwrap().0;
            let payment = MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: vizier_magic_wire::ManaPaymentChoice::Pay(
                    vizier_magic_wire::PaymentSelection {
                        floating: vec![0, 1, 2],
                        ..Default::default()
                    },
                ),
            };
            payer
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(A, 7),
                    A,
                    &payment,
                )
                .expect("recipient binds the payment continuation");
            let outcome = issued(&mut payer, &mut pending_id, A, &payment);
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
            caster = payer;
        } else {
            finish_payment(&mut caster, &mut id, outcome);
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&caster, viewer, "timely", "spell on stack");
            let mut branch = root(&caster, viewer).expect("serialized stack root");
            let mut branch_id = 2000;
            resolve(&mut branch, &mut branch_id);
            assert_result(&branch, expected_life, expected_tokens);
            for observer in [A, B] {
                view_roundtrip_and_root(&branch, observer, "timely", "resolved");
            }
        }
    }
}

#[test]
fn printed_timely_uses_creature_count_after_response_in_recipient_roots() {
    let (initial, _) = fixture([18, 20], [0, 1], true);
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "timely", "response initial");
    }
    let mut game = root(&initial, A).expect("caster root");
    let mut id = 3000;
    tap_mana(&mut game, &mut id, A, PLAINS, 3);
    let timely = object_in(&game, Some(A), ZoneKind::Hand, TIMELY);
    let cast = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: timely },
    );
    finish_payment(&mut game, &mut id, cast);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let mut game = root(&game, B).expect("responding player root");
    tap_mana(&mut game, &mut id, B, PLAINS, 1);
    let swords = object_in(&game, Some(B), ZoneKind::Hand, SWORDS);
    let MagicOutcome::Suspended(_) = submit(
        &mut game,
        &mut id,
        B,
        MagicCommand::CastSpell { object: swords },
    ) else {
        panic!("Swords target choice");
    };
    view_roundtrip_and_root(&game, A, "timely", "opponent target decision");
    view_roundtrip_and_root(&game, B, "timely", "opponent target decision");
    let mut game = root(&game, B).expect("target chooser root");
    let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let decision = game.pending_target_decision().unwrap();
    let choice = decision
        .choose_single(vizier_magic_wire::Target::Object(target))
        .unwrap();
    game.player_view_action_for_command(&mut ViewerProjection::for_player_view(B, 7), B, &choice)
        .expect("recipient binds target choice");
    id = game.pending_command_id().unwrap().0;
    let result = issued(&mut game, &mut id, B, &choice);
    finish_payment(&mut game, &mut id, result);
    resolve(&mut game, &mut id);
    assert_eq!(game.state().root_instance().players[&B].life.get(), 22);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "timely", "response resolved");
        let mut branch = root(&game, viewer).expect("Timely stack root after response");
        let mut id = 4000;
        resolve(&mut branch, &mut id);
        assert_result(&branch, 24, 0);
        for observer in [A, B] {
            view_roundtrip_and_root(&branch, observer, "timely", "response completed");
        }
    }
}
