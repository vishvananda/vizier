//! The land name that the enters trigger of Petrified Hamlet chooses is a
//! public record of that permanent (rules 607.2d and 608.2d). The name is asked
//! while the ability resolves, and the root of each recipient keeps both the
//! question and the record.
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const HAMLET: &str = "78a2972c-14f4-41f3-99f9-167948bdd73a";
const WILDS: &str = "a75445d3-1303-4bb5-89ad-26ea93fecd48";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SOURCES: &str = include_str!("entering_name_record_sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (HAMLET, A, ZoneKind::Hand),
        (WILDS, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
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
        MatchId([94; 16]),
        [94; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn the_name_chosen_on_entering_survives_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    let hamlet = object_in(&game, Some(A), ZoneKind::Hand, HAMLET);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::PlayLand { object: hamlet },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            break;
        }
        pass(&mut game, &mut id);
    }
    let choice = game.pending_value_decision().expect("name choice");
    assert_eq!(choice.player, A);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "entering-name-record", "asked");
    }
    let catalog = game.card_pack().catalog();
    let value = choice
        .candidates
        .iter()
        .find(|value| {
            let DecisionValue::CardName(name) = value else {
                return false;
            };
            catalog
                .registries
                .card_names
                .get(*name)
                .is_some_and(|entry| entry.external_id.contains("Evolving Wilds"))
        })
        .cloned()
        .expect("a land card name");
    id = game.pending_command_id().expect("name command").0;
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "entering-name-record", "recorded");
        root(&game, viewer).expect("root with the record");
    }
}
