//! Absolving Lammasu's optional printed death target survives independent roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, SUSPECTED_DESIGNATION, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LAMMASU: &str = "dbedd45e-f76c-4be7-ad89-ff57bed6626f";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FRIEND: &str = "a322ad80-e64b-4e9a-b542-3a036dc14d28";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn pending_death_trigger() -> MagicEngine {
    let pack = wire_pack(include_str!("lammasu-sources.jsonl"));
    let mut cards = vec![
        (LAMMASU, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (FRIEND, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        cards.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
    }
    let cards = cards
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([139; 16]),
        [139; 32],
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
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    let source = object_in(&game, None, ZoneKind::Battlefield, LAMMASU);
    cast_target(&mut game, &mut id, A, BOLT, source);
    for _ in 0..4 {
        if game.pending_target_decision().is_some() {
            object_in(&game, Some(A), ZoneKind::Graveyard, LAMMASU);
            return game;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("expected optional death-trigger target");
}

fn submit_target(game: &mut MagicEngine, target: Option<ObjectId>) {
    let choice = game
        .pending_target_decision()
        .expect("optional OpponentCreature target");
    assert_eq!(choice.player, A);
    let friend = object_in(game, None, ZoneKind::Battlefield, FRIEND);
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let [group] = choice.groups.as_slice() else {
        panic!("one target group")
    };
    assert!(group.legal_targets.contains(&Target::Object(bear)));
    assert!(!group.legal_targets.contains(&Target::Object(friend)));
    let mut id = game.pending_command_id().expect("target command").0;
    let outcome = submit(
        game,
        &mut id,
        A,
        MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: target.map(Target::Object).into_iter().collect(),
                divisions: vec![],
            }],
        },
    );
    finish_payment(game, &mut id, outcome);
}

fn suspected(game: &MagicEngine, oracle: &str) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == object)
        .expect("current permanent")
        .1
        .designations
        .iter()
        .any(|row| row.kind == SUSPECTED_DESIGNATION)
}

#[test]
fn printed_lammasu_decline_suspect_and_fizzle_from_independent_roots() {
    let pending = pending_death_trigger();
    for select_target in [false, true] {
        let mut selected = root(&pending, A).expect("owner root at optional target decision");
        let target = select_target.then(|| object_in(&selected, None, ZoneKind::Battlefield, BEAR));
        submit_target(&mut selected, target);
        for viewer in [A, B] {
            view_roundtrip_and_root(&selected, viewer, "lammasu", "chosen death trigger");
            let mut resolved = root(&selected, viewer).expect("independent death trigger");
            let mut id = 2_000 + u64::from(viewer.0) * 100;
            assert_eq!(resolved.state().root_instance().players[&A].life.get(), 20);
            assert!(!suspected(&resolved, BEAR));
            resolve(&mut resolved, &mut id);
            assert_eq!(resolved.state().root_instance().players[&A].life.get(), 23);
            assert_eq!(suspected(&resolved, BEAR), select_target);
            assert!(!suspected(&resolved, FRIEND));
            if select_target {
                let mut fizzled = root(&selected, viewer).expect("independent response branch");
                tap_mana(&mut fizzled, &mut id, A, MOUNTAIN, 1);
                let bear = object_in(&fizzled, None, ZoneKind::Battlefield, BEAR);
                cast_target(&mut fizzled, &mut id, A, BOLT, bear);
                resolve(&mut fizzled, &mut id);
                resolve(&mut fizzled, &mut id);
                object_in(&fizzled, Some(B), ZoneKind::Graveyard, BEAR);
                assert_eq!(fizzled.state().root_instance().players[&A].life.get(), 20);
            }
        }
    }
}
