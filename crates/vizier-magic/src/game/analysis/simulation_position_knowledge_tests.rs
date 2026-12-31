use super::*;

fn positioned() -> KnowledgeMask {
    KnowledgeMask(identities().0 | KnowledgeMask::POSITION.0)
}

fn known_library(engine: &MagicEngine) -> SimulationZoneKnowledge {
    engine
        .observe_for_simulation(PlayerId(1))
        .unwrap()
        .zones
        .into_iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .unwrap()
}

fn reorder(
    engine: &mut MagicEngine,
    after: Vec<vizier_core::ObjectId>,
    affected: Vec<vizier_core::ObjectId>,
) {
    let location = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let region = engine.active_game().regions.get(location.region).unwrap();
    let event = MagicEventKind::RegionReordered(crate::state::RegionReorderEvent {
        game: engine.state.active_game_id(),
        region: location.region,
        before: region.loose_objects.to_vec(),
        after,
        affected,
        before_identity_epoch: region.identity_epoch,
        after_identity_epoch: region.identity_epoch + 1,
    });
    commit_events(engine, vec![event]);
}

#[test]
fn simulation_sparse_position_draw_and_shuffle_lifetime_matches_production() {
    let mut live = engine(false);
    let mut world = position(&live);
    for engine in [&mut live, &mut *world.engine] {
        let cards = library(engine);
        grant(engine, &cards[4..], positioned(), &Duration::Permanent);
    }
    let known = known_library(&live);
    assert_eq!(
        known
            .positions
            .iter()
            .map(|position| position.index)
            .collect::<Vec<_>>(),
        vec![4, 5]
    );
    assert_eq!(known.known.len(), 2);
    assert_eq!(known_library(&world.engine), known);
    for engine in [&mut live, &mut *world.engine] {
        let event = crate::game::draw::next_card_event(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
            PlayerId(2),
        )
        .unwrap()
        .unwrap();
        commit_events(engine, vec![event]);
    }
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap(),
        world.engine.observe_for_simulation(PlayerId(1)).unwrap()
    );
    assert_eq!(
        known_library(&live)
            .positions
            .iter()
            .map(|position| position.index)
            .collect::<Vec<_>>(),
        vec![4]
    );
    for engine in [&mut live, &mut *world.engine] {
        let event = crate::game::shuffle::library_event(&engine.state, PlayerId(2)).unwrap();
        commit_events(engine, vec![event]);
    }
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap(),
        world.engine.observe_for_simulation(PlayerId(1)).unwrap()
    );
    assert!(known_library(&live).known.is_empty());
    assert!(known_library(&live).positions.is_empty());
}

#[test]
fn simulation_sparse_position_reorder_revokes_only_affected_cards() {
    let mut live = engine(false);
    let mut world = position(&live);
    for engine in [&mut live, &mut *world.engine] {
        let cards = library(engine);
        grant(
            engine,
            &[cards[0], cards[3], cards[5]],
            positioned(),
            &Duration::Permanent,
        );
    }
    for engine in [&mut live, &mut *world.engine] {
        let mut after = library(engine);
        let affected = vec![after[3], after[5]];
        after.swap(3, 5);
        reorder(engine, after, affected);
    }
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap(),
        world.engine.observe_for_simulation(PlayerId(1)).unwrap()
    );
    let remaining = known_library(&live);
    assert_eq!(remaining.known.len(), 1);
    assert_eq!(
        remaining
            .positions
            .iter()
            .map(|position| position.index)
            .collect::<Vec<_>>(),
        vec![0]
    );
    assert_eq!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .memory_basis,
        SimulationMemoryBasis::Unsupported
    );
}

#[test]
fn simulation_sparse_positions_do_not_reveal_unknown_order_or_private_rng() {
    let mut left = engine(false);
    let mut right = engine(true);
    let mut after = library(&right);
    after.reverse();
    after.swap(0, 1);
    let affected = library(&right);
    reorder(&mut right, after, affected);
    for engine in [&mut left, &mut right] {
        let cards = library(engine);
        grant(
            engine,
            &[cards[2], cards[5]],
            positioned(),
            &Duration::Permanent,
        );
    }
    assert_ne!(left.state.canonical_hash(), right.state.canonical_hash());
    assert_ne!(left.state.rng, right.state.rng);
    assert_eq!(
        left.observe_for_simulation(PlayerId(1)).unwrap(),
        right.observe_for_simulation(PlayerId(1)).unwrap()
    );
    for live in [&left, &right] {
        let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
        assert_eq!(observation.memory_basis, SimulationMemoryBasis::Unsupported);
        assert!(matches!(
            ObservedSimulationPosition::import(live.pack.clone(), observation),
            Err(SimulationError::IncompleteKnowledge)
        ));
    }
}

#[test]
fn simulation_temporary_position_is_not_promoted_by_permanent_identity() {
    let mut live = engine(false);
    let object = library(&live)[2];
    grant(&mut live, &[object], identities(), &Duration::Permanent);
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: live.state.active_game_id(),
        flow: live.active_flow_id(),
        turn: live.active_flow().turn.turn,
    });
    grant(&mut live, &[object], positioned(), &duration);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(
        observation.knowledge,
        SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime
    );
    assert_eq!(
        observation
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .unwrap()
            .positions
            .len(),
        1
    );
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), observation),
        Err(SimulationError::IncompleteKnowledge)
    ));
    grant(&mut live, &[object], positioned(), &Duration::Permanent);
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap().knowledge,
        SimulationKnowledgeAdmission::Complete
    );
    assert_eq!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .memory_basis,
        SimulationMemoryBasis::Unsupported
    );
}
