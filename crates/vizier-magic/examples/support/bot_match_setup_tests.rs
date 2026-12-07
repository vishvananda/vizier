//! Benchmark setup checks. Trusted inventory inspection stays in this test
//! module; bot sampling still receives only permitted observations and priors.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::CardDefId;
use vizier_magic::state::ZoneKind;

use super::*;

fn targeted_setup() -> (CardPack, MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(SPELL_PACK).unwrap();
    let (engine, decks) = setup(&pack, SimulationProfileId::DeclaredTargetedSpellsV1).unwrap();
    (pack, engine, decks)
}

#[test]
fn shuffled_targeted_opening_hands_contain_lands_and_nonlands() {
    let (pack, engine, _) = targeted_setup();
    for player in [PlayerId(1), PlayerId(2)] {
        let view = engine.project(player);
        let own = view
            .players
            .iter()
            .find(|entry| entry.id == player)
            .unwrap();
        assert_eq!(own.hand.len(), OPENING_HAND);
        assert!(own.hand.iter().any(|card| pack.is_land(card.definition)));
        assert!(own.hand.iter().any(|card| !pack.is_land(card.definition)));
        let opponent = view
            .players
            .iter()
            .find(|entry| entry.id != player)
            .unwrap();
        assert!(
            opponent.hand.is_empty(),
            "opponent identities remain hidden"
        );
        assert_eq!(opponent.hand_size, u32::try_from(OPENING_HAND).unwrap());
    }
}

#[test]
fn shuffled_targeted_setup_preserves_both_complete_inventories() {
    let (_, engine, decks) = targeted_setup();
    let context = engine.state().active_flow_context().unwrap();
    let mut components = BTreeSet::new();
    for deck in &decks {
        assert_eq!(deck.definitions.len(), 40);
        let mut actual = BTreeMap::<CardDefId, usize>::new();
        for kind in [ZoneKind::Hand, ZoneKind::Library] {
            let location = context.location(kind, Some(deck.player)).unwrap();
            let objects = context.objects_in(location).unwrap();
            let expected_size = if kind == ZoneKind::Hand {
                OPENING_HAND
            } else {
                deck.definitions.len() - OPENING_HAND
            };
            assert_eq!(objects.len(), expected_size);
            for object in objects {
                let card = context
                    .object(*object)
                    .unwrap()
                    .representation
                    .card_like()
                    .unwrap();
                *actual.entry(card.card_definition().unwrap()).or_default() += 1;
                assert_eq!(card.components().len(), 1);
                assert!(components.insert(card.components()[0]));
            }
        }
        let mut expected = BTreeMap::<CardDefId, usize>::new();
        for definition in &deck.definitions {
            *expected.entry(*definition).or_default() += 1;
        }
        assert_eq!(actual, expected);
    }
    assert_eq!(components.len(), 80);
    assert_eq!(engine.state().active_objects().count(), 80);
}

#[test]
fn shuffled_targeted_setup_is_reproducible_from_fixed_seed_and_decks() {
    let (_, first, declared) = targeted_setup();
    let (_, repeated, repeated_decks) = targeted_setup();
    assert_eq!(declared, repeated_decks);
    // Full state equality checks private library order and RNG only in the
    // trusted fixture test; neither state is supplied to a bot or sampler.
    assert_eq!(first.state(), repeated.state());
    assert_eq!(first.batches(), repeated.batches());
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(first.project(player), repeated.project(player));
    }
}
