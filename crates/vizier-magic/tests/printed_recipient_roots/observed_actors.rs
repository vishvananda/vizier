//! An ability of an unblocked attack or of a change of control keeps its
//! player and its object in the view of each player.
use crate::common::view_roundtrip_and_root;
use crate::common::{advance_quietly, issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{GameInt, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("observed_actors.jsonl");
const JEWEL: &str = "98492d7d-3b9e-4ae1-ac45-1b508d6d2670";
const BANDIT: &str = "dadae60e-b91e-435f-85e0-518dfa419530";
const ZIDANE: &str = "f267fb54-1881-464c-81af-9e03c3f3b41d";
const TREASON: &str = "9d08af23-9f4a-4097-9abc-3b17475ab744";
const BOGGART: &str = "fa110e05-6759-4eeb-96eb-9b7a8e4a94c3";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

/// The cards, each with its owner and its zone, at a step or a main phase.
fn open(rows: &[(&str, PlayerId, ZoneKind)], step: Option<StepKind>) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let library = [A, B]
        .into_iter()
        .flat_map(|player| std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 6));
    let cards = rows
        .iter()
        .copied()
        .chain(library)
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([93; 16]), [93; 32], pack, &setup).unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.step == step && (step.is_some() || turn.phase == PhaseKind::PrecombatMain) {
            return (game, id);
        }
        let result = advance_quietly(&mut game, &mut id);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    }
}

/// Attack player B with one creature, which B does not block.
fn attack_unblocked(game: &mut MagicEngine, id: &mut u64, attacker: &str) {
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![object_in(game, None, ZoneKind::Battlefield, attacker)],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let result = submit(game, id, A, attack);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    passes(game, id, 2);
    let result = submit(
        game,
        id,
        B,
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn passes(game: &mut MagicEngine, id: &mut u64, count: usize) {
    for _ in 0..count {
        pass(game, id);
    }
}

fn cards(game: &MagicEngine, zone: ZoneKind, player: Option<PlayerId>) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    let location = flow.location(zone, player).unwrap();
    flow.objects_in(location).unwrap().len()
}

#[test]
fn the_player_of_an_unblocked_attack_stays_in_both_recipient_roots() {
    let rows = [
        (JEWEL, B, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
    ];
    let (mut game, mut id) = open(&rows, Some(StepKind::DeclareAttackers));
    attack_unblocked(&mut game, &mut id, BEAR);
    assert_eq!(cards(&game, ZoneKind::Stack, None), 1);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "unblocked attack", "public record");
    }
    let hand = cards(&game, ZoneKind::Hand, Some(A));
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        let jewel = object_in(&copied, None, ZoneKind::Battlefield, JEWEL);
        let now = copied.current_characteristics(jewel).unwrap().controller;
        assert_eq!(now, Some(A), "{viewer:?}");
        let drawn = cards(&copied, ZoneKind::Hand, Some(A));
        assert_eq!(drawn, hand + 3, "{viewer:?}");
    }
}

#[test]
fn an_unblocked_attacker_stays_in_both_recipient_roots() {
    let rows = [
        (BANDIT, A, ZoneKind::Battlefield),
        (BOGGART, A, ZoneKind::Battlefield),
    ];
    let (mut game, mut id) = open(&rows, Some(StepKind::DeclareAttackers));
    attack_unblocked(&mut game, &mut id, BOGGART);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "unblocked attacker", "public record");
    }
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        let power = |oracle| {
            let object = object_in(&copied, None, ZoneKind::Battlefield, oracle);
            let current = copied.current_characteristics(object).unwrap();
            current.power.map(GameInt::get)
        };
        assert_eq!(power(BOGGART), Some(3), "{viewer:?}");
        assert_eq!(power(BANDIT), Some(2), "{viewer:?}");
    }
}

#[test]
fn a_change_of_control_has_its_ability_in_both_recipient_roots() {
    let mut rows = vec![
        (ZIDANE, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (TREASON, A, ZoneKind::Hand),
    ];
    rows.extend([(MOUNTAIN, A, ZoneKind::Battlefield); 3]);
    let (mut game, mut id) = open(&rows, None);
    let object = object_in(&game, Some(A), ZoneKind::Hand, TREASON);
    let MagicOutcome::Suspended(choice) =
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("expected a spell target")
    };
    id = game.pending_command_id().unwrap().0;
    let bear = Target::Object(object_in(&game, None, ZoneKind::Battlefield, BEAR));
    let answer = choice.choose_single(bear).unwrap();
    let mut result = issued(&mut game, &mut id, A, &answer);
    if let MagicOutcome::SuspendedPayment(payment) = result {
        id = game.pending_command_id().unwrap().0;
        result = issued_payment(&mut game, &payment, ClientCommandId(id));
        id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    // Each root compares the controllers as the spell resolves.
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        assert_eq!(cards(&copied, ZoneKind::Stack, None), 1, "{viewer:?}");
    }
    passes(&mut game, &mut id, 2);
    let permanents = cards(&game, ZoneKind::Battlefield, None);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "gained permanent", "public record");
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        let now = cards(&copied, ZoneKind::Battlefield, None);
        assert_eq!(now, permanents + 1, "{viewer:?}");
    }
}
