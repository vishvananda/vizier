//! Printed Imperial Mask and player targeting across serialized recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MASK: &str = "e4c92768-00a1-450f-8fca-81b28b353bb6";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture(mask_zone: ZoneKind) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("imperial-mask-sources.jsonl"));
    let mut rows = vec![
        (MASK, A, mask_zone),
        (BOLT, A, ZoneKind::Hand),
        (BOLT, B, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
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
        MatchId([193; 16]),
        [193; 32],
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
    (game, id)
}

fn cast_bolt(game: &mut MagicEngine, id: &mut u64, player: PlayerId, target: PlayerId) {
    let bolt = object_in(game, Some(player), ZoneKind::Hand, BOLT);
    let MagicOutcome::Suspended(choice) =
        submit(game, id, player, MagicCommand::CastSpell { object: bolt })
    else {
        panic!("printed Bolt target choice");
    };
    let command = choice
        .choose_single(Target::Player(target))
        .expect("legal player target");
    let outcome = submit(game, id, player, command);
    finish_payment(game, id, outcome);
}

#[test]
fn imperial_mask_friendly_and_opposing_player_targets_survive_both_recipient_roots() {
    let (game, _) = fixture(ZoneKind::Battlefield);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "imperial mask", "initial");
        let mut friendly = root(&game, viewer).expect("initial independent recipient");
        let mut id = 2000 + u64::from(viewer.0) * 100;
        tap_mana(&mut friendly, &mut id, A, MOUNTAIN, 1);
        cast_bolt(&mut friendly, &mut id, A, A);
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &friendly,
                recipient,
                "imperial mask",
                "friendly spell on stack",
            );
            let mut branch = root(&friendly, recipient).expect("friendly spell root");
            let mut command = 3000 + u64::from(recipient.0) * 100;
            resolve(&mut branch, &mut command);
            assert_eq!(branch.state().root_instance().players[&A].life.get(), 17);
        }

        let mut opposing = root(&game, viewer).expect("initial independent recipient");
        let mut id = 4000 + u64::from(viewer.0) * 100;
        assert!(matches!(
            pass(&mut opposing, &mut id),
            MagicOutcome::Committed(_)
        ));
        tap_mana(&mut opposing, &mut id, B, MOUNTAIN, 1);
        let bolt = object_in(&opposing, Some(B), ZoneKind::Hand, BOLT);
        let MagicOutcome::Suspended(choice) = submit(
            &mut opposing,
            &mut id,
            B,
            MagicCommand::CastSpell { object: bolt },
        ) else {
            panic!("opposing Bolt target choice");
        };
        assert!(choice.choose_single(Target::Player(A)).is_none());
        assert!(choice.choose_single(Target::Player(B)).is_some());
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &opposing,
                recipient,
                "imperial mask",
                "opponent target choice",
            );
        }
        let mut chooser = root(&opposing, B).expect("opponent's pending choice root");
        let choice = chooser.pending_target_decision().unwrap();
        let mut rejected = chooser.clone();
        let before = rejected.state().clone();
        let mut command = rejected.pending_command_id().unwrap().0;
        let forged = MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![TargetSelection {
                group_id: choice.groups[0].id,
                targets: vec![Target::Player(A)],
                divisions: Vec::new(),
            }],
        };
        assert!(matches!(
            submit(&mut rejected, &mut command, B, forged),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(rejected.state(), &before);
        let legal = choice.choose_single(Target::Player(B)).unwrap();
        chooser
            .player_view_action_for_command(&mut ViewerProjection::for_player_view(B, 7), B, &legal)
            .expect("bind legal target");
        let mut command = chooser.pending_command_id().unwrap().0;
        let outcome = submit(&mut chooser, &mut command, B, legal);
        finish_payment(&mut chooser, &mut command, outcome);
        for recipient in [A, B] {
            view_roundtrip_and_root(
                &chooser,
                recipient,
                "imperial mask",
                "opposing spell on stack",
            );
            let mut branch = root(&chooser, recipient).expect("opposing spell root");
            let mut command = 5000 + u64::from(recipient.0) * 100;
            resolve(&mut branch, &mut command);
            assert_eq!(branch.state().root_instance().players[&A].life.get(), 20);
            assert_eq!(branch.state().root_instance().players[&B].life.get(), 17);
            view_roundtrip_and_root(&branch, recipient, "imperial mask", "completed");
        }
    }
}

#[test]
fn imperial_mask_cast_from_each_serialized_recipient_root_in_a_duel() {
    let (game, _) = fixture(ZoneKind::Hand);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "imperial mask", "before cast");
        let mut branch = root(&game, viewer).expect("initial root");
        let mut id = 6000 + u64::from(viewer.0) * 100;
        tap_mana(&mut branch, &mut id, A, PLAINS, 5);
        let mask = object_in(&branch, Some(A), ZoneKind::Hand, MASK);
        let outcome = submit(
            &mut branch,
            &mut id,
            A,
            MagicCommand::CastSpell { object: mask },
        );
        finish_payment(&mut branch, &mut id, outcome);
        for recipient in [A, B] {
            view_roundtrip_and_root(&branch, recipient, "imperial mask", "mask spell on stack");
            let mut resolved = root(&branch, recipient).expect("mask spell root");
            let mut command = 7000 + u64::from(recipient.0) * 100;
            resolve(&mut resolved, &mut command);
            object_in(&resolved, None, ZoneKind::Battlefield, MASK);
            view_roundtrip_and_root(&resolved, recipient, "imperial mask", "mask entered");
        }
    }
}
