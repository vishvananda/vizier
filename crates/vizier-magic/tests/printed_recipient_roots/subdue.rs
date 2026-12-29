//! Subdue's shared target through combat and independently decoded roots.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBDUE: &str = "81bac4b8-277b-415a-9064-a80a68fd7051";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const COURSER: &str = "e876d1fc-3acd-41a3-a34b-2bfa83204393";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCE: &str = include_str!("subdue-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (BEAR, A, ZoneKind::Battlefield),
        (COURSER, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (SUBDUE, A, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 6));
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
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..30 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.player.active() == Some(A)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main phase");
}

fn stats(game: &MagicEngine, oracle: &str) -> (i64, i64) {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let current = game.current_characteristics(object).unwrap();
    (
        current.power.unwrap().get(),
        current.toughness.unwrap().get(),
    )
}

fn both_views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "subdue", stage);
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, target: &str) {
    tap_mana(game, id, A, FOREST, 1);
    let spell = object_in(game, Some(A), ZoneKind::Hand, SUBDUE);
    let MagicOutcome::Suspended(choice) =
        issued(game, id, A, &MagicCommand::CastSpell { object: spell })
    else {
        panic!("Subdue target decision");
    };
    both_views(game, "target decision");
    let chooser = root(game, A).expect("target chooser independent root");
    let pending = chooser
        .pending_target_decision()
        .expect("restored target decision");
    let restored_creature = object_in(&chooser, None, ZoneKind::Battlefield, target);
    let restored_choice = pending
        .choose_single(Target::Object(restored_creature))
        .unwrap();
    assert!(
        chooser
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &restored_choice,
            )
            .is_ok()
    );
    assert!(
        chooser
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &restored_choice,
            )
            .is_err()
    );
    assert!(choice.choose_single(Target::Player(B)).is_none());
    let land = object_in(game, None, ZoneKind::Battlefield, FOREST);
    assert!(choice.choose_single(Target::Object(land)).is_none());
    let creature = object_in(game, None, ZoneKind::Battlefield, target);
    let command = choice
        .choose_single(Target::Object(creature))
        .expect("creature target");
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::SuspendedPayment(payment) = issued(game, id, A, &command) else {
        panic!("Subdue payment decision");
    };
    both_views(game, "payment");
    let pending_id = game.pending_command_id().unwrap();
    issued_payment(game, &payment, ClientCommandId(pending_id.0));
    *id = pending_id.0 + 1;
    both_views(game, "spell on stack");
    resolve(game, id);
    object_in(game, Some(A), ZoneKind::Graveyard, SUBDUE);
}

fn advance_to(game: &mut MagicEngine, id: &mut u64, player: PlayerId, step: StepKind) {
    for _ in 0..200 {
        let flow = game.state().active_flow_context().unwrap().flow();
        if flow.turn.player.active() == Some(player)
            && flow.turn.step == Some(step)
            && flow.priority == PriorityState::Unavailable
        {
            return;
        }
        if flow.turn.step == Some(StepKind::DeclareAttackers)
            && flow.priority == PriorityState::Unavailable
        {
            let active = flow.turn.player.active().unwrap();
            assert!(matches!(
                submit(
                    game,
                    id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: vec![],
                        defender: if active == A { B } else { A },
                        bands: vec![],
                        attacker_defenders: vec![],
                    }
                ),
                MagicOutcome::Committed(_)
            ));
        } else if flow.turn.step == Some(StepKind::DeclareBlockers)
            && flow.priority == PriorityState::Unavailable
        {
            let active = flow.turn.player.active().unwrap();
            let defender = if active == A { B } else { A };
            assert!(matches!(
                submit(
                    game,
                    id,
                    defender,
                    MagicCommand::DeclareBlockers { blocks: vec![] }
                ),
                MagicOutcome::Committed(_)
            ));
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("combat step {step:?} for {player:?}");
}

fn attack(game: &mut MagicEngine, id: &mut u64) {
    advance_to(game, id, A, StepKind::DeclareAttackers);
    let attackers = [BEAR, COURSER]
        .into_iter()
        .map(|oracle| object_in(game, None, ZoneKind::Battlefield, oracle))
        .collect();
    assert!(matches!(
        issued(
            game,
            id,
            A,
            &MagicCommand::DeclareAttackers {
                attackers,
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    advance_to(game, id, A, StepKind::DeclareBlockers);
    assert!(matches!(
        issued(
            game,
            id,
            B,
            &MagicCommand::DeclareBlockers { blocks: vec![] }
        ),
        MagicOutcome::Committed(_)
    ));
}

fn damage_to(game: &mut MagicEngine, id: &mut u64, expected: i64) {
    for _ in 0..30 {
        if game.state().root_instance().players[&B].life.get() == expected {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat damage did not reduce B to {expected}");
}

fn finish_case(mut game: MagicEngine, mut id: u64, target: &str) {
    let (bear_toughness, courser_toughness, life) = if target == BEAR {
        (4, 3, 17)
    } else {
        (2, 6, 18)
    };
    assert_eq!(stats(&game, BEAR), (2, bear_toughness));
    assert_eq!(stats(&game, COURSER), (3, courser_toughness));
    attack(&mut game, &mut id);
    damage_to(&mut game, &mut id, life);
    both_views(&game, "after prevented combat damage");
    // The next A combat proves both temporary effects ended at cleanup.
    advance_to(&mut game, &mut id, A, StepKind::DeclareAttackers);
    assert_eq!(stats(&game, BEAR), (2, 2));
    assert_eq!(stats(&game, COURSER), (3, 3));
    both_views(&game, "next combat after expiry");
    attack(&mut game, &mut id);
    damage_to(&mut game, &mut id, life - 5);
    both_views(&game, "next combat damage");
}

#[test]
fn printed_subdue_mana_value_and_combat_prevention_in_independent_roots() {
    for target in [BEAR, COURSER] {
        let (mut native, mut id) = fixture();
        both_views(&native, "initial");
        cast(&mut native, &mut id, target);
        both_views(&native, "resolved prevention and pump");
        for viewer in [A, B] {
            let branch = root(&native, viewer).expect("resolved independent recipient root");
            finish_case(branch, 1000 + 100 * u64::from(viewer.0), target);
        }
        finish_case(native, id, target);
    }
}
