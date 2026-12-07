use super::*;
use crate::state::ZoneKind;
use crate::{AnalysisKnownCard, MagicEngine, ObservedSimulationPosition, SimulationKnownPosition};
use vizier_core::MatchId;

struct Fixture {
    pack: CardPack,
    observation: SimulationObservation,
    decks: Vec<SimulationDecklist>,
    forest: CardDefId,
    bears: CardDefId,
}

fn fixture() -> Fixture {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/printed-combat.vzc"
    )))
    .unwrap();
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .unwrap();
    let bears = pack
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .unwrap();
    let definitions = [forest, bears].repeat(8);
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| SimulationDecklist {
            player,
            definitions: definitions.clone(),
        })
        .collect::<Vec<_>>();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([1; 16]),
        [2; 32],
        pack.clone(),
        [
            (PlayerId(1), definitions.clone()),
            (PlayerId(2), definitions),
        ],
        3,
    )
    .unwrap();
    let observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    Fixture {
        pack,
        observation,
        decks,
        forest,
        bears,
    }
}

fn sample(fixture: &Fixture, id: u64) -> Result<SimulationHypothesis, SamplingError> {
    sample_hypothesis(
        &fixture.pack,
        &fixture.observation,
        &fixture.decks,
        [17; 32],
        id,
    )
}

fn library(fixture: &mut Fixture) -> &mut SimulationZoneKnowledge {
    fixture
        .observation
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .unwrap()
}

fn reveal_library_card(fixture: &mut Fixture) -> AnalysisHandle {
    let definition = fixture.bears;
    let handle = AnalysisHandle(900);
    library(fixture).known.push(AnalysisKnownCard {
        handle,
        definition,
        owner: PlayerId(2),
    });
    handle
}

#[test]
fn sampled_worlds_conserve_declared_copies_and_pass_native_validation() {
    let fixture = fixture();
    let position =
        ObservedSimulationPosition::import(fixture.pack.clone(), fixture.observation.clone())
            .unwrap();
    for id in 1..=32 {
        let hypothesis = sample(&fixture, id).unwrap();
        position.validate_hypothesis(&hypothesis).unwrap();
        for deck in &fixture.decks {
            let mut actual = hypothesis
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .filter(|card| card.owner == deck.player)
                .map(|card| card.definition)
                .collect::<Vec<_>>();
            actual.sort_unstable();
            let mut expected = deck.definitions.clone();
            expected.sort_unstable();
            assert_eq!(actual, expected);
        }
        for zone in &hypothesis.zones {
            if matches!(zone.kind, ZoneKind::Hand | ZoneKind::Library) {
                assert!(zone.cards.iter().all(|card| Some(card.owner) == zone.owner));
            }
        }
    }
}

#[test]
fn declared_deck_order_and_envelope_order_do_not_reveal_a_draw_order() {
    let mut fixture = fixture();
    let original = sample(&fixture, 1).unwrap();
    for deck in &mut fixture.decks {
        deck.definitions.reverse();
    }
    fixture.decks.reverse();
    fixture.observation.zones.reverse();
    assert_eq!(original, sample(&fixture, 1).unwrap());
    let another = sample(&fixture, 2).unwrap();
    assert_ne!(original.zones, another.zones);
    assert_ne!(original.independent_seed, another.independent_seed);
}

#[test]
fn fixed_top_card_stays_fixed_and_unordered_knowledge_does_not_gain_a_position() {
    let mut fixture = fixture();
    let handle = reveal_library_card(&mut fixture);
    let mut positions = BTreeSet::new();
    for id in 1..=32 {
        let hypothesis = sample(&fixture, id).unwrap();
        let zone = hypothesis
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .unwrap();
        positions.insert(
            zone.cards
                .iter()
                .position(|card| card.known_handle == Some(handle))
                .unwrap(),
        );
    }
    assert!(positions.len() > 1);
    let index = library(&mut fixture).count - 1;
    library(&mut fixture)
        .positions
        .push(SimulationKnownPosition {
            index,
            card: handle,
        });
    for id in 1..=16 {
        let hypothesis = sample(&fixture, id).unwrap();
        let zone = hypothesis
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .unwrap();
        assert_eq!(zone.cards.last().unwrap().known_handle, Some(handle));
    }
}

#[test]
fn missing_cards_are_rejected_instead_of_padding_the_hypothesis() {
    let mut fixture = fixture();
    fixture.decks[1].definitions.pop();
    assert_eq!(sample(&fixture, 1), Err(SamplingError::InconsistentCounts));
    fixture.decks[1].definitions.extend([fixture.forest; 2]);
    assert_eq!(sample(&fixture, 1), Err(SamplingError::InconsistentCounts));
}

#[test]
fn duplicate_handles_and_impossible_positions_are_rejected() {
    let mut fixture = fixture();
    let handle = reveal_library_card(&mut fixture);
    let impossible = library(&mut fixture).count;
    library(&mut fixture)
        .positions
        .push(SimulationKnownPosition {
            index: impossible,
            card: handle,
        });
    assert_eq!(
        sample(&fixture, 1),
        Err(SamplingError::InconsistentPositions)
    );
    library(&mut fixture).positions.clear();
    let known = library(&mut fixture).known[0].clone();
    library(&mut fixture).known.push(known);
    assert_eq!(sample(&fixture, 1), Err(SamplingError::InvalidObservation));
}

#[test]
fn admission_and_ownership_constraints_fail_explicitly() {
    let mut fixture = fixture();
    fixture.observation.knowledge = SimulationKnowledgeAdmission::UnsupportedPositionTracking;
    assert_eq!(sample(&fixture, 1), Err(SamplingError::IncompleteKnowledge));
    fixture.observation.knowledge = SimulationKnowledgeAdmission::Complete;
    library(&mut fixture).allowed_unknown_owners = vec![PlayerId(3)];
    assert_eq!(
        sample(&fixture, 1),
        Err(SamplingError::OwnershipConstraints)
    );
    library(&mut fixture).allowed_unknown_owners.clear();
    assert_eq!(sample(&fixture, 1), Err(SamplingError::InconsistentCounts));
}

#[path = "belief_past_tests.rs"]
mod past;
