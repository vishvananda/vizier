//! Printed Biogenic Upgrade: announced shares, doubling, and recipient roots.
use crate::common::{issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId, StateRevision};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const UPGRADE: &str = "30812870-87c0-469c-95a5-811d5a181e72";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BEETLE: &str = "3f79603a-3173-404e-8c69-b2254c1270dc";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn game() -> MagicEngine {
    let pack = wire_pack(include_str!("biogenic_sources.jsonl"));
    let mut rows = vec![
        (UPGRADE, A, ZoneKind::Hand, 0),
        (ISLAND, B, ZoneKind::Hand, 0),
        (BEAR, A, ZoneKind::Battlefield, 2),
        (BEETLE, B, ZoneKind::Battlefield, 1),
        (GIANT, A, ZoneKind::Battlefield, 0),
    ];
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield, 0),
        6,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, player, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([137; 16]),
        [137; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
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
    tap_mana(&mut game, &mut id, A, FOREST, 6);
    game
}

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn answer(game: &MagicEngine, oracles: &[&str], shares: &[i64]) -> MagicCommand {
    let pending = game
        .pending_target_decision()
        .expect("announced target decision");
    let targets = oracles
        .iter()
        .map(|oracle| Target::Object(object_in(game, None, ZoneKind::Battlefield, oracle)))
        .collect();
    MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: pending.groups[0].id,
            targets,
            divisions: shares.to_vec(),
        }],
    }
}

#[test]
fn printed_biogenic_announcements_and_doubling_in_both_serialized_roots() {
    let initial = game();
    for (viewer, opponent) in [(A, B), (B, A)] {
        let view = initial.project(viewer);
        let hand = view
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(opponent))
            .unwrap();
        assert!(
            hand.cards.is_empty(),
            "opponent hand identities remain hidden"
        );
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "biogenic", "initial");
        let ready = root(&initial, viewer).expect("initial recipient root");
        assert_eq!(power(&ready, BEAR), 4);
        assert_eq!(power(&ready, BEETLE), 2);
    }
    let mut pending = root(&initial, A).expect("caster's root");
    let spell = object_in(&pending, Some(A), ZoneKind::Hand, UPGRADE);
    let mut id = 1000;
    let MagicOutcome::Suspended(choice) = issued(
        &mut pending,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("printed target and distribution decision")
    };
    assert_eq!(choice.authority, A);
    view_roundtrip_and_root(&pending, A, "biogenic", "target chooser");
    view_roundtrip_and_root(&pending, B, "biogenic", "target observer");
    assert!(matches!(
        root(&pending, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    for (targets, shares) in [
        (vec![BEAR, BEETLE], vec![1, 1]),
        (vec![BEAR, BEETLE], vec![3, 1]),
        (vec![BEAR, BEETLE], vec![3, 0]),
        (vec![BEAR, BEAR], vec![2, 1]),
    ] {
        let mut branch = root(&pending, A).expect("chooser root");
        let command = answer(&branch, &targets, &shares);
        let before = branch.state().clone();
        let mut command_id = branch.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut branch, &mut command_id, A, command),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(branch.state(), &before);
    }
    let mut stale = root(&pending, A).expect("chooser root");
    let mut command = answer(&stale, &[BEAR], &[3]);
    if let MagicCommand::ChooseTargets {
        decision_revision, ..
    } = &mut command
    {
        *decision_revision = StateRevision(0);
    } else {
        panic!("target command")
    }
    let mut stale_id = stale.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut stale, &mut stale_id, A, command),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));

    for (targets, shares, expected) in [
        (vec![BEAR], vec![3], [12, 2, 3]),
        (vec![BEAR, BEETLE], vec![2, 1], [10, 5, 3]),
        (vec![BEAR, BEETLE, GIANT], vec![1, 1, 1], [8, 5, 5]),
    ] {
        let mut caster = root(&pending, A).expect("chooser root");
        let command = answer(&caster, &targets, &shares);
        let fence = caster.player_view_fence();
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let action = caster
            .player_view_action_for_command(&mut projection, A, &command)
            .expect("recipient binds announced division");
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        assert!(
            caster
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(B, 7),
                    B,
                    &command
                )
                .is_err()
        );
        let pending_id = caster.pending_command_id().unwrap();
        let (meta, bound) = caster
            .player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), pending_id)
            .expect("dispatch the issued target and shares");
        assert_eq!(bound, command);
        let out = caster.submit(meta, bound);
        if let MagicOutcome::SuspendedPayment(_) = &out {
            view_roundtrip_and_root(&caster, A, "biogenic", "payment chooser");
            view_roundtrip_and_root(&caster, B, "biogenic", "payment observer");
        }
        // The original capability and fence must remain stale after the choice.
        let before = caster.state().clone();
        assert!(caster.player_view_fence() != fence);
        assert!(
            caster
                .player_view_dispatch_at(
                    &fence,
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(900_001),
                )
                .is_err()
        );
        assert_eq!(caster.state(), &before);
        match out {
            MagicOutcome::SuspendedPayment(_) => {
                caster = root(&caster, A).expect("independent payer root");
                let payment = caster.pending_payment().expect("restored payment");
                let payment_command = caster.pending_command_id().unwrap();
                let paid = crate::common::issued_payment(&mut caster, &payment, payment_command);
                assert!(
                    matches!(paid, MagicOutcome::Committed(_)),
                    "payment: {paid:?}"
                );
            }
            MagicOutcome::Committed(_) => {}
            other => panic!("target/payment continuation: {other:?}"),
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&caster, viewer, "biogenic", "announced on stack");
            let forged = root_with_graph(&caster, viewer, |graph| {
                let divisions = &mut graph
                    .stack
                    .last_mut()
                    .unwrap()
                    .references
                    .choices
                    .as_mut()
                    .unwrap()
                    .divisions;
                divisions[0].amount = 0_i64.into();
                let spell = graph
                    .stack
                    .last_mut()
                    .unwrap()
                    .spell
                    .as_mut()
                    .expect("spell row");
                spell.references.choices.as_mut().unwrap().divisions[0].amount = 0_i64.into();
            });
            assert!(
                forged.is_err(),
                "zero share cannot be forged in a public root"
            );
            let wrong_total = root_with_graph(&caster, viewer, |graph| {
                let divisions = &mut graph
                    .stack
                    .last_mut()
                    .unwrap()
                    .references
                    .choices
                    .as_mut()
                    .unwrap()
                    .divisions;
                divisions[0].amount = 4_i64.into();
                let spell = graph
                    .stack
                    .last_mut()
                    .unwrap()
                    .spell
                    .as_mut()
                    .expect("spell row");
                spell.references.choices.as_mut().unwrap().divisions[0].amount = 4_i64.into();
            });
            assert!(
                wrong_total.is_err(),
                "wrong total cannot be forged in a public root"
            );
            let mut resolving = root(&caster, viewer).expect("independent stack root");
            let mut resolve_id = 2000;
            resolve(&mut resolving, &mut resolve_id);
            for (oracle, expected_power) in [BEAR, BEETLE, GIANT].into_iter().zip(expected) {
                assert_eq!(
                    power(&resolving, oracle),
                    expected_power,
                    "{oracle}, viewer {viewer:?}"
                );
            }
            for observer in [A, B] {
                view_roundtrip_and_root(&resolving, observer, "biogenic", "completed");
            }
        }
    }
}
