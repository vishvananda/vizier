#[path = "simulation_position_knowledge_tests.rs"]
mod positions;

use super::*;
use crate::state::{
    CardSubstrate, ComponentKnowledgeGrant, Duration, KnowledgeMask, MagicEventKind, RuleTag,
    RulesSource, TurnIdRef,
};

fn identities() -> KnowledgeMask {
    KnowledgeMask(KnowledgeMask::EXISTENCE.0 | KnowledgeMask::DEFINITION.0 | KnowledgeMask::FACE.0)
}

pub(super) fn commit_events(engine: &mut MagicEngine, events: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1000),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(104)), events),
        MagicOutcome::Committed(_)
    ));
}

fn grant(
    engine: &mut MagicEngine,
    objects: &[vizier_core::ObjectId],
    facts: KnowledgeMask,
    duration: &Duration,
) {
    let events = crate::game::knowledge::objects_mutations_with(
        engine.rules_query(),
        &RulesSource::Rule(RuleTag(104)),
        &[PlayerId(1)],
        objects,
        &crate::game::knowledge::ObjectKnowledgeSpec {
            facts,
            duration: duration.clone(),
        },
    )
    .unwrap();
    commit_events(engine, events);
}

fn library(engine: &MagicEngine) -> Vec<vizier_core::ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))))
        .to_vec()
}

#[test]
fn simulation_temporary_identity_is_explicitly_unavailable() {
    let mut live = engine(false);
    let object = library(&live)[0];
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: live.state.active_game_id(),
        flow: live.active_flow_id(),
        turn: live.active_flow().turn.turn,
    });
    grant(&mut live, &[object], identities(), &duration);
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(
        observation.knowledge,
        SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime
    );
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), observation),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

#[test]
fn simulation_component_tracking_is_not_replaced_with_object_knowledge() {
    let mut live = engine(false);
    let object = library(&live)[0];
    grant(&mut live, &[object], identities(), &Duration::Permanent);
    let components = match &live
        .rules_query()
        .object(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .substrate
    {
        CardSubstrate::Components { components, .. } => components.clone(),
        _ => panic!("physical card"),
    };
    let game = live.state.active_game_id();
    let knowledge = live
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .unwrap();
    let old = knowledge.object_grants.pop().unwrap();
    knowledge.component_grants.push(ComponentKnowledgeGrant {
        id: old.id,
        game,
        component: components[0],
        facts: old.facts,
        source: old.source,
        created_at: old.created_at,
        duration: old.duration,
    });
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(
        observation.knowledge,
        SimulationKnowledgeAdmission::UnsupportedKnowledgeLifetime
    );
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), observation),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

#[test]
fn simulation_noncontributing_private_grants_do_not_change_admission() {
    let mut live = engine(false);
    let before = live.observe_for_simulation(PlayerId(1)).unwrap();
    let object = library(&live)[0];
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: live.state.active_game_id(),
        flow: live.active_flow_id(),
        turn: live.active_flow().turn.turn,
    });
    grant(&mut live, &[object], KnowledgeMask::EXISTENCE, &duration);
    assert_eq!(live.observe_for_simulation(PlayerId(1)).unwrap(), before);
}

#[test]
fn simulation_permanent_identity_follows_production_draw_and_shuffle_lifetime() {
    let mut live = engine(false);
    let mut hypothesis = position(&live);
    for engine in [&mut live, &mut *hypothesis.engine] {
        let cards = library(engine);
        grant(
            engine,
            &cards[cards.len() - 2..],
            identities(),
            &Duration::Permanent,
        );
    }
    let observed = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(observed.knowledge, SimulationKnowledgeAdmission::Complete);
    assert_eq!(
        observed
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .unwrap()
            .known
            .len(),
        2
    );
    for engine in [&mut live, &mut *hypothesis.engine] {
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
    let after_draw = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(
        hypothesis
            .engine
            .observe_for_simulation(PlayerId(1))
            .unwrap(),
        after_draw
    );
    assert_eq!(
        after_draw
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .unwrap()
            .known
            .len(),
        1
    );
    for engine in [&mut live, &mut *hypothesis.engine] {
        let event = crate::game::shuffle::library_event(&engine.state, PlayerId(2)).unwrap();
        commit_events(engine, vec![event]);
    }
    let after_shuffle = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(
        hypothesis
            .engine
            .observe_for_simulation(PlayerId(1))
            .unwrap(),
        after_shuffle
    );
    assert!(
        after_shuffle
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .unwrap()
            .known
            .is_empty()
    );
}

#[test]
fn simulation_rejects_public_unlimited_mana_and_terminal_roots() {
    let mut live = engine(false);
    let game = live.state.active_game_id();
    live.state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(observation.profile, SimulationProfileId::Unsupported);
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), observation),
        Err(SimulationError::UnsupportedProfile)
    ));
    let mut live = engine(false);
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(2),
        player: PlayerId(2),
        base_revision: live.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        live.submit(meta, MagicCommand::Concede),
        MagicOutcome::Committed(_)
    ));
    let observation = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(observation.profile, SimulationProfileId::Unsupported);
}

#[test]
fn simulation_pending_private_intent_does_not_change_opponent_admission() {
    let mut live = engine(false);
    let forest = live.pack.id_for_oracle(FOREST).unwrap();
    let hand = live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    for object in &hand {
        if live.card_definition(*object) == Some(forest) {
            move_card(&mut live, *object, ZoneKind::Battlefield);
        }
    }
    let spell = *live
        .objects_in(live.location(ZoneKind::Hand, Some(PlayerId(1))))
        .first()
        .unwrap();
    let before = live.observe_for_simulation(PlayerId(2)).unwrap();
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(2000),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: live.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        live.submit(meta, MagicCommand::CastSpell { object: spell }),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(
        live.observe_for_simulation(PlayerId(1)).unwrap().profile,
        SimulationProfileId::PrintedCombatV1
    );
    assert!(
        live.observe_for_simulation(PlayerId(1))
            .unwrap()
            .payment
            .is_some()
    );
    assert_eq!(live.observe_for_simulation(PlayerId(2)).unwrap(), before);
}

#[test]
fn simulation_redundant_temporary_grant_preserves_complete_observation() {
    let mut live = engine(false);
    let object = library(&live)[0];
    grant(&mut live, &[object], identities(), &Duration::Permanent);
    let before = live.observe_for_simulation(PlayerId(1)).unwrap();
    let duration = Duration::UntilEndOfTurn(TurnIdRef {
        game: live.state.active_game_id(),
        flow: live.active_flow_id(),
        turn: live.active_flow().turn.turn,
    });
    grant(&mut live, &[object], identities(), &duration);
    let after = live.observe_for_simulation(PlayerId(1)).unwrap();
    assert_eq!(after.knowledge, SimulationKnowledgeAdmission::Complete);
    assert_eq!(after, before);
    assert_eq!(after.memory_basis, SimulationMemoryBasis::Unsupported);
    assert!(matches!(
        ObservedSimulationPosition::import(live.pack.clone(), after),
        Err(SimulationError::IncompleteKnowledge)
    ));
}
