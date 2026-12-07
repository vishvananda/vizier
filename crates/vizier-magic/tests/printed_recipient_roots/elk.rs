//! Exact printed Bestow costs, host ability loss, and reversion in recipient roots.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ELK: &str = "5bca05c1-1c0a-45f4-aa20-69f68b99cd7e";
const HAWK: &str = "a8d31e2f-7b2e-4135-8074-9e6ef778bd80";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";
const SOURCE: &str = include_str!("elk-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (ELK, A, ZoneKind::Hand),
        (HAWK, B, ZoneKind::Battlefield),
        (MURDER, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
        MatchId([116; 16]),
        [116; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn cast_elk(game: &mut MagicEngine, id: &mut u64, bestowed: bool) {
    let elk = object_in(game, Some(A), ZoneKind::Hand, ELK);
    let MagicOutcome::SuspendedModes(modes) =
        submit(game, id, A, MagicCommand::CastSpell { object: elk })
    else {
        panic!("choose Elk casting form")
    };
    let outcome = submit(
        game,
        id,
        A,
        modes
            .choose_modes(vec![ModeId(if bestowed { 2 } else { 1 })])
            .unwrap(),
    );
    let outcome = if bestowed {
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("choose bestowed host")
        };
        let host = object_in(game, None, ZoneKind::Battlefield, HAWK);
        submit(
            game,
            id,
            A,
            targets.choose_single(Target::Object(host)).unwrap(),
        )
    } else {
        outcome
    };
    finish_payment(game, id, outcome);
    resolve(game, id);
}

fn check_host(game: &MagicEngine, bestowed: bool) {
    let host = object_in(game, None, ZoneKind::Battlefield, HAWK);
    let c = game.current_characteristics(host).unwrap();
    let flying = game
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert_eq!(c.keywords.contains(&flying), !bestowed);
    assert_eq!(c.power.unwrap().get(), if bestowed { 3 } else { 1 });
    assert_eq!(c.toughness.unwrap().get(), if bestowed { 3 } else { 1 });
    let elk = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Elk")
        .unwrap();
    assert_eq!(c.type_line.subtypes.contains(&elk), bestowed);
}

fn check_creature(game: &MagicEngine) {
    let elk = object_in(game, None, ZoneKind::Battlefield, ELK);
    let c = game.current_characteristics(elk).unwrap();
    assert_eq!(c.power.unwrap().get(), 3);
    assert_eq!(c.toughness.unwrap().get(), 3);
    let creature = game
        .card_pack()
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    assert!(c.type_line.card_types.contains(&creature));
}

#[test]
fn printed_elk_forms_and_reversion_survive_both_recipient_roots() {
    let (mut ordinary, mut ordinary_id) = fixture();
    tap_mana(&mut ordinary, &mut ordinary_id, A, FOREST, 3);
    cast_elk(&mut ordinary, &mut ordinary_id, false);
    for viewer in [A, B] {
        let copy = root(&ordinary, viewer).expect("ordinary creature root");
        check_creature(&copy);
        check_host(&copy, false);
    }
    let (mut game, mut id) = fixture();
    tap_mana(&mut game, &mut id, A, FOREST, 2);
    cast_elk(&mut game, &mut id, true);
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("bestowed Aura root");
        check_host(&copy, true);
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 3);
    let host = object_in(&game, None, ZoneKind::Battlefield, HAWK);
    cast_target(&mut game, &mut id, A, MURDER, host);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("reverted creature root");
        check_creature(&copy);
        object_in(&copy, Some(B), ZoneKind::Graveyard, HAWK);
    }
}
