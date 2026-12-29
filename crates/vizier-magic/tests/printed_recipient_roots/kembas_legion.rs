//! Kemba's Legion's equipment-counted blocking capacity across recipient roots.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LEGION: &str = "338ad8c4-c89f-4e78-be28-7224fac0fd0f";
const SWORD: &str = "e842a4e5-ea0b-43ae-9ed8-93e30f4e7b8a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("kembas_legion_sources.jsonl"));
    let mut rows = vec![
        (LEGION, B, ZoneKind::Battlefield),
        (SWORD, B, ZoneKind::Battlefield),
        (PLAINS, B, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (GIANT, A, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 5));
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
        MatchId([184; 16]),
        [184; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Kemba's Legion", stage);
    }
}

fn advance(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    step: Option<StepKind>,
    phase: PhaseKind,
) {
    for _ in 0..200 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.player.active() == Some(player) && turn.phase == phase && turn.step == step {
            return;
        }
        let active = turn.player.active().expect("active player");
        let outcome = match flow.flow().priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable => match turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    game,
                    id,
                    active,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender: if active == A { B } else { A },
                        attacker_defenders: Vec::new(),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    game,
                    id,
                    if active == A { B } else { A },
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                other => panic!("unexpected step: {other:?}"),
            },
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    panic!("requested turn step");
}

fn equip(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, B, PLAINS, 1);
    let source = object_in(game, None, ZoneKind::Battlefield, SWORD);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    assert!(matches!(
        issued(game, id, B, &command),
        MagicOutcome::Suspended(_)
    ));
    views(game, "equip target");
    *game = root(game, B).expect("equip authority root");
    let choice = game.pending_target_decision().expect("equip target");
    let legion = object_in(game, None, ZoneKind::Battlefield, LEGION);
    let command = choice
        .choose_single(Target::Object(legion))
        .expect("own creature");
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, B, &command);
    if let MagicOutcome::SuspendedPayment(_) = outcome {
        *game = root(game, B).expect("payment root");
        let payment = game.pending_payment().expect("equip payment");
        *id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued_payment(game, &payment, ClientCommandId(*id)),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    let legion = object_in(game, None, ZoneKind::Battlefield, LEGION);
    assert_eq!(
        game.current_characteristics(legion)
            .unwrap()
            .power
            .unwrap()
            .get(),
        5
    );
}

fn prepare(equipped: bool) -> MagicEngine {
    let mut game = fixture();
    let mut id = 1;
    advance(&mut game, &mut id, B, None, PhaseKind::PrecombatMain);
    if equipped {
        equip(&mut game, &mut id);
    }
    advance(
        &mut game,
        &mut id,
        A,
        Some(StepKind::DeclareAttackers),
        PhaseKind::Combat,
    );
    let attackers =
        [BEAR, GIANT, MEMNITE].map(|card| object_in(&game, None, ZoneKind::Battlefield, card));
    let command = MagicCommand::DeclareAttackers {
        attackers: attackers.to_vec(),
        defender: B,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    assert!(matches!(
        issued(&mut game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    advance(
        &mut game,
        &mut id,
        A,
        Some(StepKind::DeclareBlockers),
        PhaseKind::Combat,
    );
    game
}

fn block(game: &MagicEngine, count: usize) -> MagicCommand {
    let blocker = object_in(game, None, ZoneKind::Battlefield, LEGION);
    let blocks = [BEAR, GIANT, MEMNITE]
        .into_iter()
        .take(count)
        .map(|card| BlockAssignment {
            blocker,
            attacker: object_in(game, None, ZoneKind::Battlefield, card),
        })
        .collect();
    MagicCommand::DeclareBlockers { blocks }
}

fn assert_capacity(game: &mut MagicEngine, equipped: bool, mut id: u64) {
    let capacity = if equipped { 2 } else { 1 };
    let original = game.state().clone();
    let excess = block(game, capacity + 1);
    assert!(matches!(
        submit(game, &mut id, B, excess),
        MagicOutcome::Rejected(CommandRejection::IllegalBlocker)
    ));
    assert_eq!(
        game.state(),
        &original,
        "excess assignment must not mutate state"
    );
    id += 1;
    let legal = block(game, capacity);
    let MagicCommand::DeclareBlockers { blocks } = &legal else {
        unreachable!("block builds a declaration")
    };
    let blocker = blocks[0].blocker;
    let expected: Vec<_> = blocks.iter().map(|block| block.attacker).collect();
    assert!(matches!(
        issued(game, &mut id, B, &legal),
        MagicOutcome::Committed(_)
    ));
    let flow = game.state().active_flow_context().unwrap();
    let combat = flow.flow().combat.as_ref().expect("ongoing combat");
    let assignment = combat
        .blockers
        .iter()
        .find(|entry| entry.blocker == blocker)
        .expect("Legion blocks the declared attackers");
    assert_eq!(assignment.controller, B);
    assert_eq!(assignment.attackers.len(), capacity);
    assert!(
        expected
            .iter()
            .all(|attacker| assignment.attackers.contains(attacker))
    );
    views(game, "legal block declaration");
}

#[test]
fn printed_legion_equipment_capacity_survives_both_recipient_roots() {
    for equipped in [false, true] {
        let game = prepare(equipped);
        views(&game, "before block declaration");
        let mut native = game.clone();
        assert_capacity(&mut native, equipped, 1000);
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("independent recipient root");
            assert_capacity(&mut branch, equipped, 2000 + u64::from(viewer.0) * 100);
        }
    }
}
