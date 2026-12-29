//! Printed player Aura changes only the enchanted player's nonlegendary creatures.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CURSE: &str = "71de5f9a-73e4-4a93-b199-b280687f71eb";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const LEGEND: &str = "2cb96408-9195-4e41-ad9a-f8c74fbad083";
const OTHER: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("curse_of_conformity_sources.jsonl"));
    let mut rows = vec![
        (CURSE, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (LEGEND, B, ZoneKind::Battlefield),
        (OTHER, A, ZoneKind::Battlefield),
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
        MatchId([192; 16]),
        [192; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("main phase");
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Curse of Conformity", stage);
    }
}

fn assert_state(game: &MagicEngine, applied: bool) {
    let catalog = game.card_pack().catalog();
    let bear_type = catalog.registries.subtypes.id_for("Bear").unwrap();
    let human = catalog.registries.subtypes.id_for("Human").unwrap();
    let cleric = catalog.registries.subtypes.id_for("Cleric").unwrap();
    let construct = catalog.registries.subtypes.id_for("Construct").unwrap();
    let legendary = catalog.registries.supertypes.id_for("Legendary").unwrap();
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let legend = object_in(game, None, ZoneKind::Battlefield, LEGEND);
    let other = object_in(game, None, ZoneKind::Battlefield, OTHER);
    let affected = game.current_characteristics(bear).unwrap();
    assert_eq!(affected.controller, Some(B));
    assert_eq!(
        (
            affected.power.unwrap().get(),
            affected.toughness.unwrap().get()
        ),
        if applied { (3, 3) } else { (2, 2) }
    );
    assert_eq!(affected.type_line.subtypes.contains(&bear_type), !applied);
    if applied {
        assert!(affected.type_line.subtypes.is_empty());
    }
    let protected = game.current_characteristics(legend).unwrap();
    assert_eq!(protected.controller, Some(B));
    assert_eq!(
        (
            protected.power.unwrap().get(),
            protected.toughness.unwrap().get()
        ),
        (2, 2)
    );
    assert!(protected.type_line.supertypes.contains(&legendary));
    assert!(protected.type_line.subtypes.contains(&human));
    assert!(protected.type_line.subtypes.contains(&cleric));
    let unaffected = game.current_characteristics(other).unwrap();
    assert_eq!(unaffected.controller, Some(A));
    assert_eq!(
        (
            unaffected.power.unwrap().get(),
            unaffected.toughness.unwrap().get()
        ),
        (1, 1)
    );
    assert!(unaffected.type_line.subtypes.contains(&construct));
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, PLAINS, 5);
    let spell = object_in(game, Some(A), ZoneKind::Hand, CURSE);
    assert!(matches!(
        issued(game, id, A, &MagicCommand::CastSpell { object: spell }),
        MagicOutcome::Suspended(_)
    ));
    views(game, "player target decision");
    let chooser = root(game, A).expect("target authority root");
    assert!(
        chooser
            .pending_target_decision()
            .unwrap()
            .choose_single(Target::Player(B))
            .is_some()
    );
    let choice = game.pending_target_decision().expect("target player");
    let command = choice
        .choose_single(Target::Player(B))
        .expect("opponent is legal");
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        views(game, "payment decision");
        *id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued_payment(game, &payment, ClientCommandId(*id)),
            MagicOutcome::Committed(_)
        ));
        *id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    object_in(game, None, ZoneKind::Stack, CURSE);
}

fn resolve_and_check(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    object_in(game, None, ZoneKind::Battlefield, CURSE);
    assert_state(game, true);
    views(game, "resolved continuous effect");
}

#[test]
fn printed_curse_changes_only_nonlegendary_creatures_of_enchanted_player() {
    let (mut game, mut id) = fixture();
    assert_state(&game, false);
    views(&game, "before cast");
    cast(&mut game, &mut id);
    assert_state(&game, false);
    views(&game, "curse on stack");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("stack independent root");
        assert_state(&branch, false);
        let mut next = 1000 + u64::from(viewer.0) * 100;
        resolve_and_check(&mut branch, &mut next);
        for final_viewer in [A, B] {
            let final_root = root(&branch, final_viewer).expect("effect independent root");
            assert_state(&final_root, true);
        }
    }
    resolve_and_check(&mut game, &mut id);
}
