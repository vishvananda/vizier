//! Which objects a decklist has to account for.

use super::RecipientCardConstraints;
use super::substrate_is_physical;
use crate::SimulationError;
use crate::state::{CardSubstrate, ComponentArrangement, VirtualObjectKind};
use std::collections::BTreeMap;
use vizier_core::PlayerId;

#[test]
fn an_unattributed_hand_departure_does_not_pin_the_remembered_card() {
    use crate::recipient::knowledge::{ZoneKnowledge, ZoneKnowledgeRecord};
    use crate::{SemanticLocation, SemanticRegionHandle};
    use vizier_core::DeterministicRng;
    let card = vizier_content_magic::CardDefId::from_index(3);
    let other = vizier_content_magic::CardDefId::from_index(5);
    let location = SemanticLocation {
        region: SemanticRegionHandle(1),
        container: None,
    };
    let hand = ZoneKnowledge::restore(ZoneKnowledgeRecord {
        location,
        count: 1,
        minimum: BTreeMap::from([(card, 1)]),
        positions: BTreeMap::new(),
        withdrawn: 1,
    })
    .unwrap();
    let library = ZoneKnowledge::new(location, 1).unwrap();
    let pool = BTreeMap::from([(card, 1), (other, 1)]);
    let seen = (0_u8..64)
        .map(|seed| {
            let mut rng = DeterministicRng::new_domain(b"withdrawn-deal-test", &[], [seed; 32], 0);
            super::hidden_allocation::sample(
                &pool,
                &library,
                &hand,
                &crate::SemanticHiddenRights::default(),
                &mut rng,
            )
            .unwrap()
            .1[0]
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(seen, [card, other].into_iter().collect());
}

#[test]
fn library_memory_can_exceed_the_current_count_by_its_withdrawal_allowance() {
    use crate::recipient::knowledge::{ZoneKnowledge, ZoneKnowledgeRecord};
    use crate::{SemanticLocation, SemanticRegionHandle};
    use vizier_core::DeterministicRng;
    let card = vizier_content_magic::CardDefId::from_index(3);
    let other = vizier_content_magic::CardDefId::from_index(5);
    let location = SemanticLocation {
        region: SemanticRegionHandle(1),
        container: None,
    };
    let library = ZoneKnowledge::restore(ZoneKnowledgeRecord {
        location,
        count: 1,
        minimum: BTreeMap::from([(card, 1), (other, 1)]),
        positions: BTreeMap::new(),
        withdrawn: 1,
    })
    .unwrap();
    let hand = ZoneKnowledge::new(location, 1).unwrap();
    let pool = BTreeMap::from([(card, 1), (other, 1)]);
    let mut rng = DeterministicRng::new_domain(b"withdrawn-deal-test", &[], [3; 32], 0);
    let (cards, held) = super::hidden_allocation::sample(
        &pool,
        &library,
        &hand,
        &crate::SemanticHiddenRights::default(),
        &mut rng,
    )
    .expect("a permitted allocation");
    assert!(library.permits_order(&cards));
    assert!(hand.permits_order(&held));
}

fn components() -> CardSubstrate<u32, u32, u32> {
    CardSubstrate::Components {
        definition: vizier_content_magic::CardDefId::from_index(3),
        components: std::sync::Arc::new(vec![7]),
        arrangement: ComponentArrangement::Single { component: 7 },
    }
}

fn virtual_object(kind: VirtualObjectKind) -> CardSubstrate<u32, u32, u32> {
    CardSubstrate::Virtual {
        definition: vizier_content_magic::CardDefId::from_index(3),
        owner: PlayerId(1),
        kind,
        created_by: 3,
    }
}

/// A physical card is the only kind that can consume starting inventory, from
/// a main deck or outside the game. Everything else can carry a card
/// definition without ever having been a copy in either list, and
/// reconciling one against the pool spends a copy the deck never had: Fork
/// copying a Fireball took the deck's only Fireball a second time and the
/// root refused to sample, which stopped a puzzle before any search.
#[test]
fn only_a_physical_card_is_accounted_for_by_the_decklist() {
    assert!(substrate_is_physical(&components()));
    for kind in [
        VirtualObjectKind::SpellCopy,
        VirtualObjectKind::Conjured,
        VirtualObjectKind::RulesCreated,
    ] {
        assert!(
            !substrate_is_physical(&virtual_object(kind)),
            "a {kind:?} object was never in a decklist"
        );
    }
    assert!(!substrate_is_physical(
        &CardSubstrate::<u32, u32, u32>::Token {
            definition: vizier_content_magic::TokenDefId::from_index(0),
            owner: PlayerId(2),
            created_by: 6,
            creation_colors: None,
            creation_x: None,
        }
    ));
}

#[test]
fn necessary_copies_add_disjoint_zones_without_assigning_starting_provenance() {
    let player = PlayerId(2);
    let card = vizier_content_magic::CardDefId::from_index(3);
    let other = vizier_content_magic::CardDefId::from_index(5);
    let mut facts = RecipientCardConstraints {
        public_physical: BTreeMap::from([(player, BTreeMap::from([(card, 1)]))]),
        library: BTreeMap::from([(player, BTreeMap::from([(card, 2)]))]),
        hand: BTreeMap::from([(player, BTreeMap::from([(other, 1)]))]),
        scenario: BTreeMap::new(),
        named_conjured: BTreeMap::new(),
    };
    assert_eq!(
        facts.necessary_copies(player),
        Ok(BTreeMap::from([(card, 3), (other, 1)]))
    );
    facts.scenario.insert(player, BTreeMap::from([(card, 1)]));
    assert_eq!(
        facts.necessary_copies(player),
        Ok(BTreeMap::from([(card, 2), (other, 1)]))
    );
    facts
        .library
        .get_mut(&player)
        .unwrap()
        .insert(card, u32::MAX);
    assert_eq!(
        facts.necessary_copies(player),
        Err(SimulationError::WorkBudget)
    );
}

#[test]
fn successor_sampling_preserves_contemporaneous_relation_endpoints() {
    use crate::game::test_support::{
        recipient_truth, setup_battlefield_with_pack, supported_playtest_pack,
    };
    use crate::state::{RelationEndpoint, RelationKind, RelationSnapshot};
    use crate::{
        MagicEngine, SemanticIncarnation, SemanticObjectReference, SemanticObjectState,
        SemanticPastIncarnationHandle, SemanticRootHypothesis, SemanticSnapshotHandle,
    };
    use vizier_core::{DeterministicRng, MatchId};
    const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
    let (engine, _, _, _, _) = setup_battlefield_with_pack(
        MatchId([211; 16]),
        supported_playtest_pack(),
        &[BEARS, BEARS],
        &[],
    );
    let mut graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let row = &graph.battlefield[0];
    let allowed = row.handle;
    let concurrent = graph.battlefield[1].handle;
    let handle = SemanticSnapshotHandle(1);
    graph.snapshots.push(SemanticObjectState {
        handle,
        incarnation: SemanticIncarnation::Departed(SemanticPastIncarnationHandle(1)),
        location: row.location,
        characteristics: row.characteristics.clone(),
        counters: row.counters.clone(),
        keyword_counter_stamps: row.keyword_counter_stamps.clone(),
        designations: row.designations.clone(),
        permanent: row.permanent.clone(),
        relations: vec![RelationSnapshot {
            kind: RelationKind::CombatOpponent,
            from: RelationEndpoint::Object(SemanticObjectReference::Snapshot(handle)),
            to: RelationEndpoint::Object(SemanticObjectReference::Present(concurrent)),
        }],
        representation: row.representation.clone(),
        owner: row.owner,
        references: row.references.clone(),
        foretold_at: row.foretold_at,
    });
    let baseline = recipient_truth(&engine, &graph);
    for seed in 0..16_u8 {
        let mut hypothesis = SemanticRootHypothesis {
            successors: BTreeMap::new(),
            ..baseline.clone()
        };
        let mut rng =
            DeterministicRng::new_domain(b"concurrent-successor-test", &[], [seed; 32], 0);
        super::successors::sample(engine.card_pack(), &graph, &mut hypothesis, &mut rng).unwrap();
        assert_eq!(hypothesis.successors[&handle], allowed);
        MagicEngine::from_semantic_graph(
            MatchId([212; 16]),
            [seed; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .expect("recorded opponent remains available while the other card retires");
    }
    graph.battlefield.retain(|row| row.handle != allowed);
    let mut hypothesis = SemanticRootHypothesis {
        successors: BTreeMap::new(),
        ..baseline
    };
    let mut rng = DeterministicRng::new_domain(b"concurrent-successor-test", &[], [0; 32], 0);
    super::successors::sample(engine.card_pack(), &graph, &mut hypothesis, &mut rng).unwrap();
    assert!(hypothesis.successors.is_empty());
    assert_eq!(
        hypothesis.retired_successors[&handle],
        graph.snapshots[0].representation.card_definition().unwrap()
    );
    let root = MagicEngine::from_semantic_graph(
        MatchId([213; 16]),
        [0; 32],
        engine.card_pack().clone(),
        &graph,
        &hypothesis,
    )
    .expect("unlinked history does not consume its concurrent opponent");
    // This hand-built graph has an unreferenced snapshot and noncanonical
    // handles. Verify its material inventory; real editor graphs separately
    // prove exact snapshot/graph round trips through stack sources and targets.
    assert_eq!(
        root.state
            .active_objects()
            .filter(|(object, _)| root.card_definition(*object)
                == Some(hypothesis.retired_successors[&handle]))
            .count(),
        1
    );
    assert!(root.player(PlayerId(1)).unwrap().outside_game.is_empty());
    let mut missing = hypothesis.clone();
    missing.retired_successors.clear();
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([213; 16]),
            [0; 32],
            engine.card_pack().clone(),
            &graph,
            &missing,
        ),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut substituted = hypothesis.clone();
    let other = graph
        .battlefield
        .iter()
        .find_map(|row| {
            row.representation
                .card_definition()
                .filter(|definition| *definition != hypothesis.retired_successors[&handle])
        })
        .unwrap();
    substituted.retired_successors.insert(handle, other);
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([213; 16]),
            [0; 32],
            engine.card_pack().clone(),
            &graph,
            &substituted,
        ),
        Err(SimulationError::InvalidObservation)
    ));
    let mut contradictory = hypothesis.clone();
    contradictory.successors.insert(handle, concurrent);
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([213; 16]),
            [0; 32],
            engine.card_pack().clone(),
            &graph,
            &contradictory,
        ),
        Err(SimulationError::InvalidObservation)
    ));
}
