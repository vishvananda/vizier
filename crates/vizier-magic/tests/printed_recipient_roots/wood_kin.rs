//! Bloodthirst X and protection from an instant's live targeting source.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KIN: &str = "3bc9649c-4350-4c6a-8441-dc76a5f833af";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const FLAME_SLASH: &str = "8d98d674-6811-4d45-b22a-63792e272a2b";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("wood_kin_sources.jsonl");

fn initial() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut cards = vec![
        (KIN, A, ZoneKind::Hand),
        (FLAME_SLASH, A, ZoneKind::Hand),
        (CAT, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    cards.extend(std::iter::repeat_n((SHOCK, A, ZoneKind::Hand), 3));
    cards.extend(std::iter::repeat_n(
        (MOUNTAIN, A, ZoneKind::Battlefield),
        10,
    ));
    for recipient in [A, B] {
        cards.extend(std::iter::repeat_n(
            (MOUNTAIN, recipient, ZoneKind::Library),
            6,
        ));
    }
    let cards = cards
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("official card identity"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([179; 16]),
        [179; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut command = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut command),
            MagicOutcome::Committed(_)
        ));
    }
    (game, command)
}

fn hit_opponent(game: &mut MagicEngine, command: &mut u64) {
    tap_mana(game, command, A, MOUNTAIN, 1);
    let object = object_in(game, Some(A), ZoneKind::Hand, SHOCK);
    let MagicOutcome::Suspended(choice) =
        submit(game, command, A, MagicCommand::CastSpell { object })
    else {
        panic!("Shock must announce a target")
    };
    let hit = choice
        .choose_single(Target::Player(B))
        .expect("opponent is a legal target");
    let result = submit(game, command, A, hit);
    finish_payment(game, command, result);
    resolve(game, command);
}

fn resolve_kin(game: &mut MagicEngine, command: &mut u64) {
    tap_mana(game, command, A, MOUNTAIN, 6);
    tap_mana(game, command, A, FOREST, 1);
    let object = object_in(game, Some(A), ZoneKind::Hand, KIN);
    let result = submit(game, command, A, MagicCommand::CastSpell { object });
    finish_payment(game, command, result);
    resolve(game, command);
}

fn assert_target_offer(game: &mut MagicEngine, command: &mut u64, spell: &str, accepts_kin: bool) {
    tap_mana(game, command, A, MOUNTAIN, 1);
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let MagicOutcome::Suspended(choice) =
        submit(game, command, A, MagicCommand::CastSpell { object })
    else {
        panic!("both funded spells must reach a real target offer")
    };
    let kin = object_in(game, None, ZoneKind::Battlefield, KIN);
    let cat = object_in(game, None, ZoneKind::Battlefield, CAT);
    assert_eq!(
        choice.choose_single(Target::Object(kin)).is_some(),
        accepts_kin
    );
    assert!(choice.choose_single(Target::Object(cat)).is_some());
    let copy = root(game, A).expect("chooser reconstructs the printed target offer");
    let choice = copy
        .pending_target_decision()
        .expect("reconstructed choice");
    let kin = object_in(&copy, None, ZoneKind::Battlefield, KIN);
    let cat = object_in(&copy, None, ZoneKind::Battlefield, CAT);
    assert_eq!(
        choice.choose_single(Target::Object(kin)).is_some(),
        accepts_kin
    );
    assert!(choice.choose_single(Target::Object(cat)).is_some());
}

#[test]
fn printed_wood_kin_tracks_damage_and_refuses_instant_targets_from_independent_roots() {
    let (mut game, mut command) = initial();
    hit_opponent(&mut game, &mut command);
    hit_opponent(&mut game, &mut command);
    assert_eq!(game.state().root_instance().players[&B].life.get(), 16);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("root keeps this turn's damage history");
        let mut id = 1_000;
        resolve_kin(&mut copy, &mut id);
        let kin = object_in(&copy, None, ZoneKind::Battlefield, KIN);
        let characteristics = copy.current_characteristics(kin).unwrap();
        assert_eq!(characteristics.power.unwrap().get(), 7);
        assert_eq!(characteristics.toughness.unwrap().get(), 7);
        view_roundtrip_and_root(&copy, viewer, "wood-kin", "after bloodthirst entry");

        let mut instant = root(&copy, viewer).unwrap();
        assert_target_offer(&mut instant, &mut 2_000, SHOCK, false);
        let mut sorcery = root(&copy, viewer).unwrap();
        assert_target_offer(&mut sorcery, &mut 3_000, FLAME_SLASH, true);
    }
}
