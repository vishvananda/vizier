//! A created ability keeps what it needs in the view of each player: the land
//! return that it creates itself, the one player that it watches, and the one
//! token that a reflexive ability names.
use crate::common::{
    advance_quietly, issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("created_payloads.jsonl");
const FISSURE: &str = "202e45d6-8c7a-46db-85fb-634aa77b4097";
const LAUNCHER: &str = "7fb88a5d-9b72-4da9-ade4-d09cadd7e1cb";
const FORUM: &str = "6a9cc11b-a223-46f0-bf58-c1e08ad1253d";
const SPLITTER: &str = "452e3f5f-ce17-4682-966b-5cc100210aee";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

/// The cards, each with its owner, its zone and the position of its host.
fn open(
    rows: &[(&str, PlayerId, ZoneKind, Option<usize>)],
    ready: impl Fn(&MagicEngine) -> bool,
) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let library = [A, B]
        .into_iter()
        .flat_map(|player| std::iter::repeat_n((SWAMP, player, ZoneKind::Library, None), 4));
    let cards = rows
        .iter()
        .copied()
        .chain(library)
        .map(|(oracle, owner, zone, attached_to)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to,
        })
        .collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let mut game = MagicEngine::new_puzzle(MatchId([92; 16]), [92; 32], pack, &setup).unwrap();
    let mut id = 1;
    while !ready(&game) {
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

/// Cast a card with one target, pay for it and let it resolve.
fn cast(game: &mut MagicEngine, id: &mut u64, player: PlayerId, oracle: &str, target: Target) {
    let object = object_in(game, Some(player), ZoneKind::Hand, oracle);
    let MagicOutcome::Suspended(choice) =
        issued(game, id, player, &MagicCommand::CastSpell { object })
    else {
        panic!("expected a spell target")
    };
    *id = game.pending_command_id().unwrap().0;
    let mut result = issued(game, id, player, &choice.choose_single(target).unwrap());
    if let MagicOutcome::SuspendedPayment(payment) = result {
        *id = game.pending_command_id().unwrap().0;
        result = issued_payment(game, &payment, ClientCommandId(*id));
        *id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn passes(game: &mut MagicEngine, id: &mut u64, count: usize) {
    for _ in 0..count {
        pass(game, id);
    }
}

#[test]
fn a_created_ability_earthbends_in_both_recipient_roots() {
    let mut rows = vec![
        (BEAR, B, ZoneKind::Battlefield, None),
        (FISSURE, A, ZoneKind::Hand, None),
        (MURDER, A, ZoneKind::Hand, None),
    ];
    rows.extend([(SWAMP, A, ZoneKind::Battlefield, None); 6]);
    let (mut game, mut id) = open(&rows, |game| {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase == PhaseKind::PrecombatMain && turn.step.is_none()
    });
    let bear = Target::Object(object_in(&game, None, ZoneKind::Battlefield, BEAR));
    cast(&mut game, &mut id, A, FISSURE, bear);
    passes(&mut game, &mut id, 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "created ability", "public record");
    }
    cast(&mut game, &mut id, A, MURDER, bear);
    passes(&mut game, &mut id, 2);
    assert!(game.pending_target_decision().is_some());
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "earthbend", "public target");
    }
    let mut copied = root(&game, A).unwrap();
    let mut local = copied.pending_command_id().unwrap().0;
    id = game.pending_command_id().unwrap().0;
    for (engine, command) in [(&mut copied, &mut local), (&mut game, &mut id)] {
        let land = object_in(engine, None, ZoneKind::Battlefield, SWAMP);
        let pending = engine.pending_target_decision().unwrap();
        let answer = pending.choose_single(Target::Object(land)).unwrap();
        let next = issued(engine, command, A, &answer);
        assert!(matches!(next, MagicOutcome::Committed(_)), "{next:?}");
        passes(engine, command, 2);
        let power = engine.current_characteristics(land).unwrap().power;
        assert_eq!(power.map(vizier_magic_wire::state::GameInt::get), Some(4));
    }
}

#[test]
fn the_watched_player_stays_in_both_recipient_roots() {
    let rows = [
        (BEAR, A, ZoneKind::Battlefield, None),
        (LAUNCHER, A, ZoneKind::Battlefield, Some(0)),
        (SHOCK, B, ZoneKind::Hand, None),
        (MOUNTAIN, B, ZoneKind::Battlefield, None),
    ];
    let (mut game, mut id) = open(&rows, |game| {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.step == Some(StepKind::DeclareAttackers)
    });
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![object_in(&game, None, ZoneKind::Battlefield, BEAR)],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let result = submit(&mut game, &mut id, A, attack);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    passes(&mut game, &mut id, 2);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "watched player", "public record");
    }
    // The player of each root casts a spell, which the watcher observes.
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        pass(&mut copied, &mut local);
        cast(&mut copied, &mut local, B, SHOCK, Target::Player(A));
        let flow = copied.state().active_flow_context().unwrap();
        let stack = flow.location(ZoneKind::Stack, None).unwrap();
        assert_eq!(flow.objects_in(stack).unwrap().len(), 2, "{viewer:?}");
    }
}

/// The powers of the creatures on the battlefield, in rising order.
fn powers(game: &MagicEngine) -> Vec<i64> {
    let flow = game.state().active_flow_context().unwrap();
    let battlefield = flow.location(ZoneKind::Battlefield, None).unwrap();
    let mut powers = flow
        .objects_in(battlefield)
        .unwrap()
        .iter()
        .filter_map(|object| game.current_characteristics(*object).unwrap().power)
        .map(vizier_magic_wire::state::GameInt::get)
        .collect::<Vec<_>>();
    powers.sort_unstable();
    powers
}

#[test]
fn a_reflexive_ability_names_its_token_in_both_recipient_roots() {
    let rows = [
        (FORUM, A, ZoneKind::Battlefield, None),
        (BEAR, A, ZoneKind::Battlefield, None),
        (SPLITTER, A, ZoneKind::Graveyard, None),
    ];
    let (mut game, mut id) = open(&rows, |game| game.pending_target_decision().is_some());
    assert_eq!(powers(&game), [2, 2]);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "created token", "public target");
    }
    let mut copied = root(&game, A).unwrap();
    let mut local = copied.pending_command_id().unwrap().0;
    id = game.pending_command_id().map_or(id, |pending| pending.0);
    for (engine, command) in [(&mut copied, &mut local), (&mut game, &mut id)] {
        let card = object_in(engine, Some(A), ZoneKind::Graveyard, SPLITTER);
        let pending = engine.pending_target_decision().unwrap();
        let answer = pending.choose_single(Target::Object(card)).unwrap();
        let next = issued(engine, command, A, &answer);
        assert!(matches!(next, MagicOutcome::Committed(_)), "{next:?}");
        for viewer in [A, B] {
            view_roundtrip_and_root(engine, viewer, "reflexive ability", "public record");
        }
    }
    // Each player's root resolves the ability to the same token.
    for viewer in [A, B] {
        let mut copied = root(&game, viewer).unwrap();
        let mut local = 9000;
        passes(&mut copied, &mut local, 2);
        assert_eq!(powers(&copied), [2, 4], "{viewer:?}");
    }
}
