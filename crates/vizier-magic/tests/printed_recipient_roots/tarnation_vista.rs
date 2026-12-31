//! Typed color-set production through a suspended mana activation.
use crate::common::{issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    ManaKind, ModeId, ObjectReference, ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const VISTA: &str = "b0be3f25-edb1-4299-959c-9aad909730ca";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const WOLF: &str = "a35c2e20-eb90-4132-b65f-be1fcb569819";
const PIKER: &str = "50608184-90d3-43d2-a221-deb186c78323";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn fixture(zone: ZoneKind, permanents: &[(&str, PlayerId)]) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("tarnation_vista.jsonl"));
    let card = |id: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![card(VISTA, A, zone), card(PLAINS, A, ZoneKind::Battlefield)];
    for &(name, player) in permanents {
        cards.push(card(name, player, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        for _ in 0..4 {
            cards.push(card(BEAR, player, ZoneKind::Library));
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    main_phase(&mut game, &mut id, 0);
    (game, id)
}

fn main_phase(game: &mut MagicEngine, id: &mut u64, minimum_turn: u64) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap().flow();
        let turn = &flow.turn;
        if turn.ordinal >= minimum_turn
            && turn.player.active() == Some(A)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
            && matches!(flow.priority, PriorityState::Window { holder: A, .. })
        {
            return;
        }
        let active = turn.player.active().expect("active player");
        let defender = if active == A { B } else { A };
        let outcome = match &flow.priority {
            PriorityState::Window { .. } => pass(game, id),
            PriorityState::Unavailable if turn.step == Some(StepKind::DeclareAttackers) => submit(
                game,
                id,
                active,
                MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender,
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            ),
            PriorityState::Unavailable if turn.step == Some(StepKind::DeclareBlockers) => submit(
                game,
                id,
                defender,
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            ),
            PriorityState::Unavailable | PriorityState::TriggerPlacement { .. } => {
                panic!("unexpected decision at {:?}", turn.step)
            }
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("expected a main phase for the land controller");
}

fn tap(game: &mut MagicEngine, id: &mut u64, ability_ordinal: u32) -> MagicOutcome {
    let source = object_in(game, None, ZoneKind::Battlefield, VISTA);
    issued(
        game,
        id,
        A,
        &MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    )
}

fn tapped(game: &MagicEngine, oracle: &str) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    let ObjectRole::Permanent(permanent) = &game.state().active_object(object).unwrap().role else {
        panic!("expected a land");
    };
    permanent.tapped
}

fn check_output(game: &MagicEngine, expected: &[ManaKind]) {
    assert!(tapped(game, VISTA));
    let source = object_in(game, None, ZoneKind::Battlefield, VISTA);
    let players = &game.state().active_instance().players;
    assert!(players[&B].mana.is_empty());
    let pool = &players[&A].mana;
    assert_eq!(pool.len(), expected.len());
    for (unit, kind) in pool.iter().zip(expected) {
        assert_eq!(unit.kind, *kind);
        assert_eq!(unit.amount.get(), 1);
        assert_eq!(unit.source, ObjectReference::Live(source));
    }
}

fn pay(game: &mut MagicEngine, expected: &[ManaKind]) {
    let pending = game.pending_payment().expect("one generic mana");
    let id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &pending, id),
        MagicOutcome::Committed(_)
    ));
    assert!(tapped(game, PLAINS));
    check_output(game, expected);
}

fn payment_root(game: &MagicEngine) -> MagicEngine {
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.is_private_wait_for(B));
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, A).expect("controller can continue its decision")
}

fn paid_activation(game: &mut MagicEngine, id: &mut u64, expected: &[ManaKind]) {
    assert!(matches!(
        tap(game, id, 3),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(&mut payment_root(game), expected);
    pay(game, expected);
    for viewer in [A, B] {
        check_output(&root(game, viewer).unwrap(), expected);
    }
}

#[test]
fn paid_activation_unions_only_controlled_monocolored_permanents() {
    let (mut game, mut id) = fixture(
        ZoneKind::Battlefield,
        &[
            (BEAR, A),
            (BEAR, A),
            (CRAB, A),
            (WOLF, A),
            (PIKER, B),
            (MEMNITE, A),
        ],
    );
    let expected = [ManaKind::Blue, ManaKind::Green];
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut command = 1;
        paid_activation(&mut copy, &mut command, &expected);
    }
    paid_activation(&mut game, &mut id, &expected);
}

#[test]
fn empty_set_still_pays_and_taps() {
    let (mut game, mut id) = fixture(
        ZoneKind::Battlefield,
        &[(WOLF, A), (MEMNITE, A), (PIKER, B)],
    );
    paid_activation(&mut game, &mut id, &[]);
}

#[test]
fn entry_color_is_stored_but_does_not_color_the_land() {
    let (mut game, mut id) = fixture(ZoneKind::Hand, &[]);
    for viewer in [A, B] {
        root(&game, viewer).expect("before land play");
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, VISTA);
    assert!(matches!(
        issued(&mut game, &mut id, A, &MagicCommand::PlayLand { object }),
        MagicOutcome::SuspendedModes(_)
    ));
    // The played land and its first entry question are public. Only A
    // may answer, including when continuing the root reconstructed for B.
    for viewer in [A, B] {
        let mut copy = root_with_graph(&game, viewer, |graph| {
            assert!(graph.pending);
            assert!(!graph.is_private_wait_for(viewer));
            assert_eq!(graph.decision_control.unwrap().authority, A);
            let entry = graph.pending_entry_values.as_ref().expect("public entry");
            assert!(entry.land_play);
            assert_eq!(entry.command_player, A);
            assert_eq!(entry.decision_player, A);
            assert!(entry.chosen.is_empty());
        })
        .expect("public land entry root");
        let pending = copy.pending_mode_decision().unwrap();
        assert_eq!(pending.authority, A);
        assert_eq!(pending.player, A);
        assert_eq!((pending.minimum, pending.maximum), (1, 1));
        assert_eq!(pending.modes, (1..=5).map(ModeId).collect::<Vec<_>>());
        let mut resume = copy.pending_command_id().unwrap().0;
        let command = pending.choose_modes(vec![ModeId(3)]).unwrap();
        assert!(matches!(
            issued(&mut copy, &mut resume, A, &command),
            MagicOutcome::Committed(_)
        ));
        assert!(tapped(&copy, VISTA));
    }
    let choice = game.pending_mode_decision().unwrap();
    id = game.pending_command_id().unwrap().0;
    let command = choice.choose_modes(vec![ModeId(3)]).unwrap();
    assert!(matches!(
        issued(&mut game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        assert!(tapped(&root(&game, viewer).unwrap(), VISTA));
    }
    let next = game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .ordinal
        + 1;
    main_phase(&mut game, &mut id, next);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut command = 1;
        assert!(matches!(
            tap(&mut copy, &mut command, 2),
            MagicOutcome::Committed(_)
        ));
        check_output(&copy, &[ManaKind::Black]);
    }
    paid_activation(&mut game, &mut id, &[]);
}
