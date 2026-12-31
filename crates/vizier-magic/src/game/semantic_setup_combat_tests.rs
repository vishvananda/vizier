use super::*;
use crate::game::evaluator::RuntimeQueries;
use crate::state::{
    AttackOrigin, AttackerAssignment, BlockStatus, CombatId, CombatStage, CombatState,
    DamageAssignmentPhase, DamageStepKind, DamageStepState, DefenderRef, ObjectReference,
    PhaseKind, PriorityState, StepKind, TurnMachineState,
};

fn prepared(has_history: bool) -> (SemanticSetup, TurnMachineState, PriorityState, CombatState) {
    let mut setup = SemanticSetup::new(fresh()).unwrap();
    let attacker = place(&mut setup, 971, 0);
    let blocker = place_for(&mut setup, 971, 0, PlayerId(2));
    let engine = setup.engine();
    let mut turn = engine.active_flow().turn.clone();
    turn.phase = PhaseKind::Combat;
    turn.step = Some(StepKind::FirstStrikeCombatDamage);
    turn.step_ordinal += 1;
    let priority = PriorityState::Window {
        holder: PlayerId(1),
        started_with: PlayerId(1),
        passed: vec![],
        revision: engine.state.revision,
    };
    let event = vizier_core::EventSeq(engine.state.next_event.0 - 1);
    let combat = CombatState {
        id: CombatId(1),
        phase_owner: PlayerId(1),
        attacking_players: vec![PlayerId(1)],
        defending_players: vec![PlayerId(2)],
        declared_defenders: std::collections::BTreeSet::new(),
        player_attacks: std::collections::BTreeSet::new(),
        had_attackers: true,
        stage: CombatStage::Damage,
        attackers: vec![AttackerAssignment {
            attacker,
            controller: PlayerId(1),
            origin: AttackOrigin::EffectMadeAttacking,
            declared_defender: DefenderRef::Player(PlayerId(2)),
            current_defender: Some(DefenderRef::Player(PlayerId(2))),
            defending_player: PlayerId(2),
            declared_at: event,
            block_status: if has_history {
                BlockStatus::BecameBlocked { event }
            } else {
                BlockStatus::Unblocked
            },
            band: None,
            blockers_seen: if has_history {
                [ObjectReference::Live(blocker)].into()
            } else {
                std::collections::BTreeSet::new()
            },
        }],
        blockers: vec![],
        // A first striker that has since lost the ability. No extra hit is due.
        damage_step: Some(Box::new(DamageStepState {
            kind: DamageStepKind::FirstStrike,
            assignment_phase: DamageAssignmentPhase::default(),
            first_step_occurred: true,
            first_step_non_strikers: vec![],
            assignments: vec![],
        })),
    };
    (setup, turn, priority, combat)
}

fn pass(engine: &mut MagicEngine) {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority");
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1000),
        actor: ActorId(u64::from(holder.0)),
        player: holder,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn semantic_setup_initializes_retained_combat_without_replaying_declarations() {
    for blocked in [false, true] {
        let (mut setup, turn, priority, combat) = prepared(blocked);
        let expected = combat.clone();
        setup
            .initialize_combat(turn.clone(), priority.clone(), combat)
            .unwrap();
        let mut engine = setup.finish().unwrap();
        assert_eq!(engine.active_flow().combat.as_deref(), Some(&expected));
        assert!(
            engine
                .batches()
                .iter()
                .flat_map(|batch| &batch.events)
                .all(|event| { !matches!(event.kind, MagicEventKind::CombatChanged { .. }) })
        );
        if blocked {
            let attacker = &expected.attackers[0];
            assert_eq!(
                engine.rules_query().object_was_blocked_only_by_this_combat(
                    &ObjectReference::Live(attacker.attacker),
                    attacker.blockers_seen.first().unwrap()
                ),
                Some(true)
            );
        }
        assert!(
            engine
                .clone()
                .with_initial_combat(turn, priority, expected)
                .is_err(),
            "live engines cannot use initialization"
        );
        let mut restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        for _ in 0..2 {
            pass(&mut engine);
            pass(&mut restored);
        }
        assert_eq!(engine.active_flow().turn.step, Some(StepKind::CombatDamage));
        assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 20);
        assert_eq!(engine.state, restored.state);
        assert_eq!(engine.batches(), restored.batches());
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}

#[test]
fn normal_events_still_cannot_invent_blocker_history() {
    let (mut setup, turn, priority, combat) = prepared(true);
    let engine = setup.engine();
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    let events = vec![
        MagicEventKind::TurnChanged {
            game,
            flow,
            before: engine.active_flow().turn.clone(),
            after: turn,
        },
        MagicEventKind::PriorityChanged {
            game,
            flow,
            before: engine.active_flow().priority.clone(),
            after: priority,
        },
        MagicEventKind::CombatChanged {
            game,
            flow,
            before: None,
            after: Some(combat.into()),
        },
    ];
    let before = setup.engine().serialization_record();
    assert!(setup.stage(events).is_err());
    assert_eq!(setup.engine().serialization_record(), before);
}

#[test]
fn combat_initialization_rejects_invalid_facts_atomically_and_poisoned_setup() {
    let (mut setup, turn, priority, mut combat) = prepared(true);
    combat.attackers[0].attacker = ObjectId::try_from_parts(9999, 1).unwrap();
    let before = setup.engine().serialization_record();
    assert!(setup.initialize_combat(turn, priority, combat).is_err());
    assert_eq!(setup.engine().serialization_record(), before);
    assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
}

#[test]
fn combat_initialization_enforces_setup_capacity_before_mutating() {
    let (mut setup, turn, priority, combat) = prepared(false);
    setup.staged = MAX_SEMANTIC_SETUP_EVENTS;
    let before = setup.engine().serialization_record();
    assert_eq!(
        setup.initialize_combat(turn, priority, combat),
        Err(SemanticSetupError::Limit)
    );
    assert_eq!(setup.engine().serialization_record(), before);
    assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
}

#[test]
fn combat_initialization_cannot_overwrite_a_previous_baseline() {
    let (mut setup, turn, priority, combat) = prepared(true);
    setup
        .initialize_combat(turn.clone(), priority.clone(), combat.clone())
        .unwrap();
    let before = setup.engine().serialization_record();
    assert!(setup.initialize_combat(turn, priority, combat).is_err());
    assert_eq!(setup.engine().serialization_record(), before);
    assert!(matches!(setup.finish(), Err(SemanticSetupError::Poisoned)));
}

#[test]
fn owned_fresh_engine_can_finish_an_initial_combat() {
    let seed = fresh();
    let (_, mut turn, mut priority, mut combat) = prepared(false);
    turn.step = Some(StepKind::BeginningOfCombat);
    combat.stage = CombatStage::Beginning;
    combat.attackers.clear();
    combat.had_attackers = false;
    combat.damage_step = None;
    let PriorityState::Window { revision, .. } = &mut priority else {
        panic!("window");
    };
    *revision = seed.state.revision;
    let expected = combat.clone();
    let engine = seed.with_initial_combat(turn, priority, combat).unwrap();
    assert_eq!(engine.active_flow().combat.as_deref(), Some(&expected));
    assert!(engine.boundary_work.is_none());
}

#[test]
fn native_turn_graph_preserves_ordered_grants_and_shared_anchors() {
    use crate::state::{PhaseGrant, ScheduledPart, TurnGrant};
    let (mut setup, mut turn, priority, combat) = prepared(true);
    let source = ObjectReference::Live(combat.attackers[0].attacker);
    let created_at = setup.engine().state.next_timestamp;
    let schedule = turn.schedule_mut();
    schedule.upcoming_turns = [
        TurnGrant {
            player: PlayerId(2),
            source: Some(source.clone()),
            created_at,
        },
        TurnGrant {
            player: PlayerId(1),
            source: None,
            created_at,
        },
    ]
    .into();
    schedule.extra_phases = [PhaseGrant {
        upkeep_only: false,
        phase: PhaseKind::Combat,
        source,
        created_at,
    }]
    .into();
    schedule
        .skipped
        .insert(ScheduledPart::Step(StepKind::Upkeep));
    setup.initialize_combat(turn, priority, combat).unwrap();
    let engine = setup.finish().unwrap();
    let graph = engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let source = graph
        .battlefield
        .iter()
        .find(|row| row.owner == PlayerId(1))
        .unwrap()
        .handle;
    assert_eq!(graph.turn.turn, graph.history.current_turn);
    assert_eq!(graph.turn.started_at, graph.history.turn_started_at);
    assert_eq!(
        graph.turn.normal_turn_player,
        engine.active_flow().turn.normal_turn_player
    );
    let graph_schedule = graph.turn.schedule().expect("schedule");
    assert_eq!(graph_schedule.upcoming_turns[0].player, PlayerId(2));
    assert_eq!(graph_schedule.upcoming_turns[1].player, PlayerId(1));
    assert_eq!(
        graph_schedule.upcoming_turns[0].source,
        Some(crate::SemanticObjectReference::Present(source))
    );
    assert_eq!(graph_schedule.upcoming_turns[1].source, None);
    assert_eq!(
        graph_schedule.extra_phases[0].source,
        crate::SemanticObjectReference::Present(source)
    );
    assert_eq!(
        graph_schedule.extra_phases[0].created_at,
        graph_schedule.upcoming_turns[0].created_at
    );
    assert!(
        graph_schedule
            .skipped
            .contains(&ScheduledPart::Step(StepKind::Upkeep))
    );
}
