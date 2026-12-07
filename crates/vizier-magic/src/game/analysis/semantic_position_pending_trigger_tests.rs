use super::scalars::action;
use super::*;
use crate::game::semantic_setup::{SemanticSetup, SemanticSetupError};
use crate::state::{DamageState, ObjectReference, PermanentState, TriggerId, TriggerPlacement};
use crate::{
    LocalPendingTrigger, SemanticObjectReference, SemanticTriggeredAnnouncement,
    SimulationActionKind,
};

fn setup(pack: CardPack) -> SemanticSetup {
    let deck = [
        "Soul Warden",
        "Grizzly Bears",
        "Lightning Bolt",
        "Forest",
        "Forest",
    ]
    .map(|name| pack.id_for_name(name).unwrap())
    .to_vec();
    let mut engine = MagicEngine::new(
        MatchId([99; 16]),
        [99; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
    )
    .unwrap();
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut setup = SemanticSetup::new(engine).unwrap();
    let engine = setup.engine();
    let creatures =
        ["Soul Warden", "Grizzly Bears"].map(|name| engine.pack.id_for_name(name).unwrap());
    let mut requests = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        for object in engine.objects_in(engine.location(ZoneKind::Library, Some(player))) {
            let battlefield = player == PlayerId(1)
                && creatures.contains(&engine.card_definition(*object).unwrap());
            let role = if battlefield {
                ObjectRole::Permanent(PermanentState {
                    base_controller: player,
                    controlled_since: engine.active_flow().turn.started_at,
                    tapped: false,
                    tap_state_epoch: engine.state.next_timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: 0.into(),
                        deathtouch_sources: vec![],
                        last_marked_at: None,
                    },
                    battlefield_timestamp: engine.state.next_timestamp,
                    last_declared_attacker_turn: None,
                })
            } else {
                ObjectRole::ZoneCard
            };
            requests.push(ZoneChangeRequest::move_to(
                *object,
                game,
                engine.location(
                    if battlefield {
                        ZoneKind::Battlefield
                    } else {
                        ZoneKind::Hand
                    },
                    (!battlefield).then_some(player),
                ),
                RegionPlacement::Top,
                role,
            ));
        }
    }
    let batch = engine.zone_batch(&requests).unwrap();
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    setup
}

fn facts(position: &SemanticPosition) -> (SemanticTriggeredAnnouncement, SemanticObjectReference) {
    let graph = position.references(PlayerId(1)).unwrap();
    let record = &graph.stack[0].references;
    (record.triggered.clone().unwrap(), record.source.unwrap())
}

fn bindings(
    position: &SemanticPosition,
    setup: &SemanticSetup,
) -> BTreeMap<AnalysisHandle, ObjectId> {
    let context = position.context(PlayerId(1)).unwrap();
    let engine = setup.engine();
    // These two visible fixture permanents have distinct definitions. A general
    // importer must bind repeated physical copies through the complete graph.
    context
        .view
        .battlefield
        .iter()
        .map(|card| {
            let crate::VisiblePermanentDefinition::Card(definition) = card.definition else {
                panic!("card");
            };
            let local = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .find(|id| engine.card_definition(**id) == Some(definition))
                .unwrap();
            (context.handle(card.handle).unwrap(), *local)
        })
        .collect()
}

fn reference(
    reference: &SemanticObjectReference,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<ObjectReference, crate::SimulationError> {
    match reference {
        SemanticObjectReference::Present(handle) => bindings
            .get(handle)
            .copied()
            .map(ObjectReference::Live)
            .ok_or(crate::SimulationError::IncompleteKnowledge),
        SemanticObjectReference::Snapshot(_) => Err(crate::SimulationError::IncompleteKnowledge),
    }
}

fn queued(
    setup: &SemanticSetup,
    facts: &SemanticTriggeredAnnouncement,
    source: SemanticObjectReference,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    id: TriggerId,
) -> crate::state::PendingTrigger {
    facts
        .reconstruct_pending(
            setup.engine(),
            LocalPendingTrigger {
                source: reference(&source, bindings).unwrap(),
                trigger: id,
                caused_by: setup.engine().state.next_event,
                placement: TriggerPlacement::Waiting,
            },
            |value| reference(value, bindings),
        )
        .unwrap()
}

fn enqueue(
    setup: &mut SemanticSetup,
    trigger: crate::state::PendingTrigger,
) -> Result<(), SemanticSetupError> {
    let engine = setup.engine();
    let before = engine.active_flow().pending_triggers.clone();
    let mut after = before.clone();
    after.push_back(trigger);
    setup.stage(vec![MagicEventKind::PendingTriggersChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before,
        after,
    }])
}

#[test]
fn semantic_pending_trigger_initializes_a_fresh_engine_without_replaying_casts() {
    let original = super::trigger_payload::subject(false);
    let original_record = original.position.engine.serialization_record();
    let (facts, source) = facts(&original);
    let mut setup = setup(original.position.engine.pack.clone());
    assert!(setup.engine().active_flow().pending_triggers.is_empty());
    assert!(
        setup
            .engine()
            .objects_in(setup.engine().location(ZoneKind::Stack, None))
            .is_empty()
    );
    let bindings = bindings(&original, &setup);
    assert!(bindings.iter().any(|(handle, local)| {
        original
            .context(PlayerId(1))
            .unwrap()
            .object(*handle)
            .unwrap()
            != *local
    }));
    let id = setup.engine().state.next_trigger;
    let pending = queued(&setup, &facts, source, &bindings, id);
    enqueue(&mut setup, pending.clone()).unwrap();
    assert_eq!(setup.engine().state.next_trigger.0, id.0 + 1);
    let engine = setup.finish().unwrap();
    // Ordinary boundary placement consumes the queue and allocates the actual
    // stack object/instance. No historical cast or creature-entry event ran.
    assert!(engine.active_flow().pending_triggers.is_empty());
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
    assert_eq!(stack.len(), 1);
    let ObjectRole::StackAbility(ability) = &engine.rules_query().object(stack[0]).unwrap().role
    else {
        panic!("ability");
    };
    assert_ne!(ability.instance.0, 0);
    assert_eq!(ability.captured, pending.captured);
    assert!(
        matches!(pending.origin, crate::state::PendingTriggerOrigin::Card { program, .. } if program == ability.program)
    );
    assert_eq!(
        engine.state.components.len(),
        original.position.engine.state.components.len()
    );
    vizier_core::ValidateDomain::validate(&engine.state).unwrap();
    crate::state::validate_pinned_content(&engine.state, &engine.pack).unwrap();
    let fresh = HypotheticalPosition::new(engine, 99, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    for position in [&original, &fresh] {
        let resolved = action(
            &action(position, SimulationActionKind::Pass),
            SimulationActionKind::Pass,
        );
        assert!(resolved.observe(PlayerId(1)).unwrap().stack.is_empty());
        assert_eq!(
            resolved
                .position
                .engine
                .player(PlayerId(1))
                .unwrap()
                .life
                .get(),
            21
        );
        assert_eq!(resolved.observe(PlayerId(1)).unwrap().battlefield.len(), 2);
    }
    assert_eq!(
        original.position.engine.serialization_record(),
        original_record
    );
}

#[test]
fn semantic_pending_trigger_allocation_uses_the_reducer_and_poisons_failed_setup() {
    let original = super::trigger_payload::subject(false);
    let (facts, source) = facts(&original);
    let mut setup = setup(original.position.engine.pack.clone());
    let bindings = bindings(&original, &setup);
    let next = setup.engine().state.next_trigger;
    // The pure constructor can describe a future member of a contiguous batch.
    // Omitting its predecessors must fail the real queue allocation transaction.
    let pending = queued(&setup, &facts, source, &bindings, TriggerId(next.0 + 3));
    assert!(enqueue(&mut setup, pending).is_err());
    assert_eq!(setup.engine().state.next_trigger, next);
    assert!(setup.engine().active_flow().pending_triggers.is_empty());
    assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
}

#[test]
fn semantic_pending_trigger_rejects_retired_ids_and_lost_ownership() {
    let original = super::trigger_payload::subject(false);
    let (mut facts, source) = facts(&original);
    let setup = setup(original.position.engine.pack.clone());
    let bindings = bindings(&original, &setup);
    let source = reference(&source, &bindings).unwrap();
    let local = |trigger| LocalPendingTrigger {
        source: source.clone(),
        trigger,
        caused_by: setup.engine().state.next_event,
        placement: TriggerPlacement::Waiting,
    };
    assert!(
        facts
            .reconstruct_pending(setup.engine(), local(TriggerId(0)), |value| reference(
                value, &bindings
            ))
            .is_err()
    );
    facts.owner = PlayerId(2);
    assert!(
        facts
            .reconstruct_pending(
                setup.engine(),
                local(setup.engine().state.next_trigger),
                |value| reference(value, &bindings)
            )
            .is_err()
    );
}
