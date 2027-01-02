//! A computed number of mana is split among colors over several choices (rule
//! 608.2d). The root of each recipient keeps the number that is left and the
//! numbers chosen before.
use crate::common::{advance_quietly, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RELIC: &str = "008cb342-79f5-4df6-a6b7-0e9e22ed693f";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCES: &str = include_str!("computed_color_split_sources.jsonl");

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![(RELIC, A, ZoneKind::Battlefield)];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Library), 3));
    rows.extend(std::iter::repeat_n((ISLAND, B, ZoneKind::Library), 3));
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
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn choose(game: &mut MagicEngine, ordinal: usize) -> MagicOutcome {
    let choice = game.pending_value_decision().expect("number question");
    let mut id = game.pending_command_id().expect("number command").0;
    let value: DecisionValue = choice.candidates[ordinal];
    submit(
        game,
        &mut id,
        A,
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value,
        },
    )
}

#[test]
fn a_split_of_a_computed_number_of_mana_survives_both_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    let relic = object_in(&game, None, ZoneKind::Battlefield, RELIC);
    // The second ability of the artifact puts one charge counter on it.
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: relic,
                ability_ordinal: 1,
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    resolve(&mut game, &mut id);
    // The trigger at the next first main phase of A asks for the numbers.
    for _ in 0..80 {
        if game.pending_value_decision().is_some() {
            break;
        }
        if game.project(A).stack.is_empty() {
            advance_quietly(&mut game, &mut id);
        } else {
            pass(&mut game, &mut id);
        }
    }
    assert!(game.pending_value_decision().is_some(), "first number");
    // One mana: none of the first color, so the choices go on.
    choose(&mut game, 0);

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "computed-color-split", "number");
    }
    // A view of the other player holds no authority to answer.
    match root(&game, B) {
        Ok(_) | Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer root: {error:?}"),
    }
    let mut copy = root(&game, A).expect("root of the chooser");
    choose(&mut copy, 1);
    while copy.pending_value_decision().is_some() {
        choose(&mut copy, 0);
    }
    assert!(copy.project(A).stack.is_empty(), "the ability resolved");
}
