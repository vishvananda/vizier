//! Candidate printed-card proof. The runtime/compiler path is not yet admitted.
use crate::common::{finish_payment, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{CardDefId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ABERRATION: &str = "9b55fb72-237d-4935-b645-8ebc6eb4140e";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";

fn definition(engine: &MagicEngine, object: ObjectId) -> CardDefId {
    engine
        .state()
        .active_flow_context()
        .unwrap()
        .objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .representation
        .card_like()
        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
        .unwrap()
}

fn before_trigger() -> (MagicEngine, Vec<CardDefId>, usize) {
    let pack = wire_pack(include_str!("consuming_aberration_sources.jsonl"));
    let rows = [
        (ABERRATION, A, ZoneKind::Battlefield),
        (BAUBLE, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Library),
        (FOREST, B, ZoneKind::Graveyard),
        (BAUBLE, B, ZoneKind::Library),
        (FOREST, B, ZoneKind::Library),
        (BEAR, B, ZoneKind::Library),
    ];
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
        MatchId([117; 16]),
        [117; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..8 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PrecombatMain
        {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase,
        PhaseKind::PrecombatMain
    );
    // The engine stores library contents bottom-to-top; derive the actual
    // prefix from the native setup before any recipient is reconstructed.
    let forest = game.card_pack().id_for_oracle(FOREST).unwrap();
    let library = region(&game, B, ZoneKind::Library);
    let mut prefix = Vec::new();
    for object in library.iter().rev() {
        let def = definition(&game, *object);
        prefix.push(def);
        if def == forest {
            break;
        }
    }
    assert!(!prefix.is_empty());
    assert_eq!(prefix.last(), Some(&forest));
    let length = library.len();
    let bauble = object_in(&game, Some(A), ZoneKind::Hand, BAUBLE);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: bauble },
    );
    finish_payment(&mut game, &mut id, outcome);
    (game, prefix, length)
}

#[test]
fn printed_aberration_trigger_resolves_from_both_serialized_recipient_roots() {
    let (game, prefix, original_library_len) = before_trigger();
    for viewer in [A, B] {
        // root() first encodes and decodes that viewer's PlayerView.
        let mut branch = root(&game, viewer).expect("independent recipient root");
        let mut id = 8000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut id);
        // The owner arranges several cards that enter a graveyard at the same
        // time (rule 404.3).
        let question = branch.pending_object_group_decision();
        assert_eq!(question.is_some(), prefix.len() > 1);
        if let Some(question) = question {
            assert!(question.ordered && question.player == B);
            let order = question.choose(question.candidates.clone()).unwrap();
            id = branch.pending_command_id().unwrap().0;
            let arranged = submit(&mut branch, &mut id, B, order);
            assert!(matches!(arranged, MagicOutcome::Committed(_)));
        }
        let mut actual = region(&branch, B, ZoneKind::Graveyard)
            .into_iter()
            .map(|object| definition(&branch, object))
            .collect::<Vec<_>>();
        let mut expected = prefix.clone();
        expected.push(branch.card_pack().id_for_oracle(FOREST).unwrap());
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected);
        assert_eq!(
            region(&branch, B, ZoneKind::Library).len(),
            original_library_len - prefix.len()
        );
        let object = object_in(&branch, None, ZoneKind::Battlefield, ABERRATION);
        let current = branch.current_characteristics(object).unwrap();
        let expected_size = i64::try_from(prefix.len() + 1).unwrap();
        assert_eq!(current.power.unwrap().get(), expected_size);
        assert_eq!(current.toughness.unwrap().get(), expected_size);
    }
}
