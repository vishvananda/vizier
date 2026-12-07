use super::*;
use crate::state::{Duration, KnowledgeMask, OpeningHandStatus, RuleTag, RulesSource};

fn completed_bottom() -> MagicEngine {
    let mut live = bottoming();
    let choice = imported(&live, PlayerId(1))
        .legal_actions(32)
        .unwrap()
        .actions
        .remove(0);
    advance(&mut live, PlayerId(1), choice.kind, true);
    advance(&mut live, PlayerId(1), SimulationActionKind::Keep, true);
    live
}

fn own_library(live: &MagicEngine, viewer: PlayerId) -> SimulationZoneKnowledge {
    live.observe_for_simulation(viewer)
        .unwrap()
        .zones
        .into_iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(viewer))
        .unwrap()
}

#[test]
fn simulation_memory_rebuilds_both_actor_views_after_real_mulligan() {
    let live = completed_bottom();
    for viewer in [PlayerId(1), PlayerId(2)] {
        let world = imported(&live, viewer);
        for actor in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                live.observe_for_simulation(actor).unwrap(),
                world.engine.observe_for_simulation(actor).unwrap()
            );
        }
        let player = live
            .observe_for_simulation(viewer)
            .unwrap()
            .players
            .into_iter()
            .find(|player| player.id == PlayerId(1))
            .unwrap();
        assert_eq!(player.opening_hand.status, OpeningHandStatus::Kept);
        assert_eq!(player.opening_hand.bottom_count(), 1);
    }
    assert_eq!(own_library(&live, PlayerId(1)).positions.len(), 1);
    assert!(own_library(&live, PlayerId(2)).positions.is_empty());
}

#[test]
fn simulation_memory_belongs_to_the_sampled_world_not_the_real_opponent() {
    let live = completed_bottom();
    let viewer = PlayerId(2);
    let observation = live.observe_for_simulation(viewer).unwrap();
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation.clone()).unwrap();
    let first = true_hypothesis(&live, viewer, 99);
    let a = root.materialize(&first).unwrap();
    let mut second = first.clone();
    let library = second
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
        .unwrap();
    let other = library
        .cards
        .iter()
        .position(|card| card.definition != library.cards[0].definition)
        .unwrap();
    library.cards.swap(0, other);
    let b = root.materialize(&second).unwrap();
    assert_eq!(
        a.engine.observe_for_simulation(viewer).unwrap(),
        observation
    );
    assert_eq!(
        b.engine.observe_for_simulation(viewer).unwrap(),
        observation
    );
    assert_eq!(a.information_key(viewer), b.information_key(viewer));
    assert_ne!(
        a.information_key(PlayerId(1)),
        b.information_key(PlayerId(1))
    );
    let a_memory = own_library(&a.engine, PlayerId(1));
    let b_memory = own_library(&b.engine, PlayerId(1));
    assert_eq!(a_memory.known.len(), 1);
    assert_eq!(b_memory.known.len(), 1);
    assert_ne!(a_memory.known[0].definition, b_memory.known[0].definition);
    assert_eq!(own_library(&live, PlayerId(1)), a_memory);
    assert_eq!(a.planning_cycle_key(), a.fork().planning_cycle_key());
    assert_ne!(a.planning_cycle_key(), b.planning_cycle_key());
}

#[test]
fn simulation_memory_unexplained_recipient_facts_reject_without_scanning_opponent_grants() {
    let mut live = completed_bottom();
    let before = live.observe_for_simulation(PlayerId(2)).unwrap();
    let cards = live
        .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
        .to_vec();
    let mut events = crate::game::knowledge::objects_mutations(
        live.rules_query(),
        &RulesSource::Rule(RuleTag(104)),
        &[PlayerId(1)],
        &cards[1..2],
    )
    .unwrap();
    for event in &mut events {
        if let crate::state::MagicEventKind::ObjectKnowledgeGranted { grants, .. } = event {
            for grant in grants {
                grant.duration = Duration::Permanent;
                grant.facts = KnowledgeMask(
                    KnowledgeMask::EXISTENCE.0
                        | KnowledgeMask::DEFINITION.0
                        | KnowledgeMask::FACE.0
                        | KnowledgeMask::POSITION.0,
                );
            }
        }
    }
    super::super::knowledge::commit_events(&mut live, events);
    assert_eq!(live.observe_for_simulation(PlayerId(2)).unwrap(), before);
    let ordinary = ObservedSimulationPosition::import(live.pack.clone(), before).unwrap();
    let world = ordinary
        .materialize(&true_hypothesis(&live, PlayerId(2), 51))
        .unwrap();
    assert_eq!(own_library(&world.engine, PlayerId(1)).known.len(), 1);
    let own = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(own.memory_basis, SimulationMemoryBasis::Unsupported);
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), own),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

#[test]
fn simulation_memory_forged_or_missing_bottom_positions_are_not_silently_completed() {
    let live = completed_bottom();
    for change in 0..4 {
        let mut observation = live.observe_for_simulation(PlayerId(1)).unwrap();
        let library = observation
            .zones
            .iter_mut()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
            .unwrap();
        match change {
            0 => library.positions.clear(),
            1 => library.positions[0].index = library.count - 1,
            2 => library.known.clear(),
            _ => observation.players[0].opening_hand.free_mulligans = 1,
        }
        assert!(ObservedSimulationPosition::import(live.pack.clone(), observation).is_err());
    }
}

#[test]
fn simulation_memory_remembers_bottom_through_real_draws_for_both_observers() {
    let mut live = completed_bottom();
    let remembered = own_library(&live, PlayerId(1)).known[0].definition;
    for _ in 0..7 {
        let count = live
            .objects_in(live.location(ZoneKind::Library, Some(PlayerId(1))))
            .len();
        if count == 0 {
            break;
        }
        let event = crate::game::draw::next_card_event(
            &live.state,
            &live.pack,
            &live.characteristic_rules,
            PlayerId(1),
        )
        .unwrap()
        .unwrap();
        super::super::knowledge::commit_events(&mut live, vec![event]);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let world = imported(&live, viewer);
            for actor in [PlayerId(1), PlayerId(2)] {
                assert_eq!(
                    live.observe_for_simulation(actor).unwrap(),
                    world.engine.observe_for_simulation(actor).unwrap()
                );
            }
        }
        let memory = own_library(&live, PlayerId(1));
        if count > 1 {
            assert_eq!(memory.known[0].definition, remembered);
        } else {
            assert!(memory.known.is_empty());
            let own = live.observe_for_simulation(PlayerId(1)).unwrap();
            assert!(
                own.zones
                    .iter()
                    .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
                    .unwrap()
                    .known
                    .iter()
                    .any(|card| card.definition == remembered)
            );
        }
    }
}

#[test]
fn simulation_evaluation_opening_facts_are_public_and_preserve_recipient_view() {
    let live = completed_bottom();
    let viewer = PlayerId(2);
    let observation = live.observe_for_simulation(viewer).unwrap();
    let root = ObservedSimulationPosition::import(live.pack.clone(), observation.clone()).unwrap();
    let first = true_hypothesis(&live, viewer, 99);
    let mut twin = first.clone();
    let library = twin
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(1)))
        .unwrap();
    let other = library
        .cards
        .iter()
        .position(|card| card.definition != library.cards[0].definition)
        .unwrap();
    library.cards.swap(0, other);
    let a = root.materialize(&first).unwrap();
    let b = root.materialize(&twin).unwrap();
    let visible = a.observe_for_evaluation(viewer);
    // Evaluation omits offers when this recipient is not the cached actor.
    // All other public facts must match the ordinary recipient projection.
    let mut expected = a.observe(viewer);
    assert!(!expected.actions.is_empty());
    expected.actions.clear();
    expected.priority.has_useful_actions = false;
    assert_eq!(visible.view, expected);
    assert_eq!(visible, b.observe_for_evaluation(viewer));
    assert_eq!(
        visible.opening_hands,
        observation
            .players
            .iter()
            .map(|player| (player.id, player.opening_hand))
            .collect::<Vec<_>>()
    );
    assert_ne!(
        own_library(&a.engine, PlayerId(1)).known,
        own_library(&b.engine, PlayerId(1)).known
    );
    let bottom = bottoming();
    let pending = imported(&bottom, PlayerId(1));
    let evaluated = pending.observe_for_evaluation(PlayerId(1));
    let state = evaluated
        .opening_hands
        .iter()
        .find(|(player, _)| *player == PlayerId(1))
        .unwrap()
        .1;
    assert_eq!(state.status, OpeningHandStatus::Bottoming);
    assert_eq!(state.bottom_count(), 1);
    assert_eq!(
        evaluated
            .view
            .players
            .iter()
            .find(|player| player.id == PlayerId(1))
            .unwrap()
            .hand_size,
        3
    );
}
