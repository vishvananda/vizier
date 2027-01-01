//! The player who cast a creature from hand keeps its automatic reveal.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{A, B, BOOKWORM, MEMNITE, PLAINS, advance};
use crate::common::{finish_payment, issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    CAST_ORIGIN_DESIGNATION, GameInt, HistoryFactKind, PhaseKind, PlayerTally, TypedValue, ZoneKind,
};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticReferenceGraph, SemanticRowRepresentation, SimulationError, Target,
};

const SOURCE: &str = include_str!("cast_origin.jsonl");
const MASK: &str = "05ac866d-0405-4d25-986a-c10fcfc097e6";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn masked_spell() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (BOOKWORM, A, ZoneKind::Battlefield),
        (MASK, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
    ];
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, owner, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([132; 16]),
        [132; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20, 20],
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, PhaseKind::PrecombatMain, A);
    let source = object_in(&game, None, ZoneKind::Battlefield, MASK);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let outcome = submit(&mut game, &mut id, A, command);
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("expected the Mask X choice, got {outcome:?}");
    };
    let zero = variables.choose_x(0_i64.into()).unwrap();
    id = game.pending_command_id().unwrap().0;
    let outcome = submit(&mut game, &mut id, A, zero);
    finish_payment(&mut game, &mut id, outcome);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
        panic!("expected the private creature choice, got {outcome:?}");
    };
    let memnite = object_in(&game, Some(A), ZoneKind::Hand, MEMNITE);
    assert_eq!(choice.candidates, vec![memnite]);
    id = game.pending_command_id().unwrap().0;
    let outcome = submit(&mut game, &mut id, A, choice.choose(memnite).unwrap());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    (game, id)
}

fn shock(game: &mut MagicEngine) {
    let creature = object_in(game, None, ZoneKind::Battlefield, MEMNITE);
    assert_eq!(game.object_owner(creature), Some(B));
    assert_eq!(
        game.current_characteristics(creature).unwrap().controller,
        Some(B)
    );
    let object = object_in(game, Some(A), ZoneKind::Hand, SHOCK);
    let mut id = 100;
    let announce = issued(game, &mut id, A, &MagicCommand::CastSpell { object });
    assert!(matches!(announce, MagicOutcome::Suspended(_)));
    let target = game
        .pending_target_decision()
        .unwrap()
        .choose_single(Target::Object(creature))
        .unwrap();
    id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &target);
    assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
    let command = game.pending_command_id().unwrap();
    let payment = game.pending_payment().unwrap();
    let paid = issued_payment(game, &payment, command);
    assert!(matches!(paid, MagicOutcome::Committed(_)), "{paid:?}");
    id = command.0 + 1;
    resolve(game, &mut id);
    object_in(game, Some(B), ZoneKind::Graveyard, MEMNITE);
}

fn reveals(graph: &SemanticReferenceGraph) -> Vec<PlayerId> {
    let mut actors = Vec::new();
    for fact in &graph.rules_history {
        if let HistoryFactKind::Tallied {
            player,
            tally: PlayerTally::TurnedPermanentFaceUp,
            amount,
        } = &fact.kind
        {
            assert_eq!(amount.get(), 1);
            actors.push(*player);
        }
    }
    actors
}

#[test]
fn automatic_reveal_uses_the_original_hand_after_ownership_and_control_change() {
    let (game, _) = masked_spell();
    // Model a transfer on the stack. The controller at resolution differs
    // from the player whose hand supplied the spell.
    let mut changed = root_with_graph(&game, A, |graph| {
        let spell = graph.stack[0].spell.as_mut().unwrap();
        assert_eq!(spell.characteristics.controller, Some(A));
        spell.characteristics.controller = Some(B);
    })
    .unwrap();
    resolve(&mut changed, &mut 50);
    // A later ownership transfer leaves both the controller and owner B.
    let transferred = root_with_graph(&changed, B, |graph| {
        let row = graph
            .battlefield
            .iter_mut()
            .find(|row| row.representation.is_face_down())
            .unwrap();
        assert_eq!(row.owner, A);
        assert_eq!(row.characteristics.controller, Some(B));
        row.owner = B;
    })
    .unwrap();
    for viewer in [A, B] {
        let mut restored = root_with_graph(&transferred, viewer, |graph| {
            assert!(reveals(graph).is_empty());
            let row = graph
                .battlefield
                .iter()
                .find(|row| row.representation.is_face_down())
                .unwrap();
            assert_eq!(row.owner, B);
            assert_eq!(row.characteristics.controller, Some(B));
        })
        .unwrap();
        shock(&mut restored);
        for recipient in [A, B] {
            root_with_graph(&restored, recipient, |graph| {
                assert_eq!(reveals(graph), vec![A]);
            })
            .unwrap();
        }
    }
}

// Cast records encode one-based zone, caster, then one-based zone owner.
const HAND: i64 = 2;
const OWNER_UNIT: i64 = 8 * (1 << 16);
const FROM_A: i64 = HAND + 8 + 2 * OWNER_UNIT;

#[test]
fn masked_spell_roots_require_the_original_hand_before_resolution() {
    let (game, _) = masked_spell();
    for viewer in [A, B] {
        let invalid = root_with_graph(&game, viewer, |graph| {
            let spell = graph.stack[0].spell.as_mut().unwrap();
            spell
                .designations
                .retain(|record| record.kind != CAST_ORIGIN_DESIGNATION);
        });
        assert!(matches!(invalid, Err(SimulationError::InvalidObservation)));
        let changed_hand = root_with_graph(&game, viewer, |graph| {
            let spell = graph.stack[0].spell.as_mut().unwrap();
            let origin = spell
                .designations
                .iter_mut()
                .find(|record| record.kind == CAST_ORIGIN_DESIGNATION)
                .unwrap();
            origin.value = TypedValue::Integer(GameInt::new(FROM_A + OWNER_UNIT));
        });
        assert!(matches!(
            changed_hand,
            Err(SimulationError::InvalidObservation)
        ));
        let mut restored = root_with_graph(&game, viewer, |graph| {
            let spell = graph.stack[0].spell.as_ref().unwrap();
            assert_eq!(spell.representation.known().is_some(), viewer == A);
        })
        .unwrap();
        resolve(&mut restored, &mut 100);
        root_with_graph(&restored, viewer, |graph| {
            assert!(reveals(graph).is_empty());
        })
        .unwrap();
    }
}

#[test]
fn known_and_opaque_masked_permanents_require_a_unique_hand_origin() {
    let (mut game, mut id) = masked_spell();
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            let row = graph
                .battlefield
                .iter()
                .find(|row| row.representation.is_face_down())
                .unwrap();
            match &row.representation {
                SemanticRowRepresentation::Known(card) => {
                    assert_eq!(viewer, A);
                    assert_eq!(
                        card.card_definition(),
                        game.card_pack().id_for_oracle(MEMNITE)
                    );
                }
                SemanticRowRepresentation::OpaqueFaceDown(_) => assert_eq!(viewer, B),
            }
            let origin = row
                .designations
                .iter()
                .find(|record| record.kind == CAST_ORIGIN_DESIGNATION)
                .unwrap();
            assert_eq!(origin.value, TypedValue::Integer(GameInt::new(FROM_A)));
        })
        .unwrap();
        let duplicate = root_with_graph(&game, viewer, |graph| {
            let row = graph
                .battlefield
                .iter_mut()
                .find(|row| row.representation.is_face_down())
                .unwrap();
            let origin = row
                .designations
                .iter()
                .find(|record| record.kind == CAST_ORIGIN_DESIGNATION)
                .unwrap()
                .clone();
            row.designations.push(origin);
        });
        assert!(duplicate.is_err());
        for value in [
            None,
            Some(FROM_A + 1),               // Graveyard.
            Some(HAND + 8),                 // Hand without a player.
            Some(FROM_A + 90 * OWNER_UNIT), // Hand of an unknown player.
        ] {
            let invalid = root_with_graph(&game, viewer, |graph| {
                let row = graph
                    .battlefield
                    .iter_mut()
                    .find(|row| row.representation.is_face_down())
                    .unwrap();
                let index = row
                    .designations
                    .iter()
                    .position(|record| record.kind == CAST_ORIGIN_DESIGNATION)
                    .unwrap();
                if let Some(number) = value {
                    row.designations[index].value = TypedValue::Integer(GameInt::new(number));
                } else {
                    row.designations.remove(index);
                }
            });
            assert!(matches!(invalid, Err(SimulationError::InvalidObservation)));
        }
    }
}
