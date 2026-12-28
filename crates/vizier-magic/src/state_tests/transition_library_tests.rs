//! Placement evidence must agree with topology and insertion-time indexes.
use super::*;
use crate::state::{LibraryEdge, LibraryPlacementEvidence, LibraryPlacementOrder};

fn setup(edge: LibraryEdge) -> (MagicState, ZoneChangeBatch) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let mut state = new_state();
    let hand = region(&state, ZoneKind::Hand, Some(PlayerId(1)));
    let library = region(&state, ZoneKind::Library, Some(PlayerId(1)));
    add_card(&mut state, &pack, PlayerId(1), library);
    let card = add_card(&mut state, &pack, PlayerId(1), hand);
    let batch = propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &[ZoneChangeRequest::move_to(
            card,
            state.root_game,
            library,
            match edge {
                LibraryEdge::Top => RegionPlacement::Top,
                LibraryEdge::Bottom => RegionPlacement::Bottom,
            },
            ObjectRole::ZoneCard,
        )
        .with_library_placement(LibraryPlacementEvidence {
            edge,
            order: LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        })],
    )
    .unwrap();
    (state, batch)
}

#[test]
fn validates_library_edges_and_rejects_inconsistent_evidence_without_mutation() {
    for edge in [LibraryEdge::Top, LibraryEdge::Bottom] {
        let (state, batch) = setup(edge);
        let original = state.clone();
        let mut applied = state.clone();
        apply_committed_event(&mut applied, &zone_event(&state, batch.clone())).unwrap();
        assert_ne!(applied, state);
        for corruption in 0..5 {
            let mut bad = batch.clone();
            let transition = &mut bad.transitions[0];
            let evidence = transition.library_placement.as_mut().unwrap();
            match corruption {
                0 => {
                    evidence.edge = match edge {
                        LibraryEdge::Top => LibraryEdge::Bottom,
                        LibraryEdge::Bottom => LibraryEdge::Top,
                    }
                }
                1 => evidence.order = LibraryPlacementOrder::ChosenBy(PlayerId(9)),
                2 => transition.successors.clear(),
                3 => {
                    let graveyard = region(&state, ZoneKind::Graveyard, Some(PlayerId(1)));
                    transition.successors[0].object.location = graveyard;
                    transition.successors[0].to.location = graveyard;
                    transition.successors[0].to.index = 0;
                }
                4 => {
                    transition.successors[0].object.game =
                        crate::state::GameInstanceId::from_index(1);
                }
                _ => unreachable!(),
            }
            let mut attempt = state.clone();
            assert!(apply_committed_event(&mut attempt, &zone_event(&state, bad)).is_err());
            assert_eq!(attempt, original);
        }
    }
}

#[test]
fn zone_event_hash_commits_to_edge_and_disclosure_authority() {
    let (state, batch) = setup(LibraryEdge::Top);
    let digest = |batch| {
        let mut hash = vizier_core::CanonicalHasher::new(b"vizier-test-library-placement");
        crate::state::event_hash::hash_committed_event(&mut hash, &zone_event(&state, batch));
        hash.finish()
    };
    let original = digest(batch.clone());
    for evidence in [
        None,
        Some(LibraryPlacementEvidence {
            edge: LibraryEdge::Top,
            order: LibraryPlacementOrder::Public,
        }),
        Some(LibraryPlacementEvidence {
            edge: LibraryEdge::Top,
            order: LibraryPlacementOrder::ChosenBy(PlayerId(2)),
        }),
        Some(LibraryPlacementEvidence {
            edge: LibraryEdge::Bottom,
            order: LibraryPlacementOrder::ChosenBy(PlayerId(1)),
        }),
    ] {
        let mut changed = batch.clone();
        changed.transitions[0].library_placement = evidence;
        assert_ne!(digest(changed), original);
    }
}
