use super::*;
use crate::game::{damage_history, damage_triggers, permanent_tap_triggers, triggers};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, StepKind, TurnId, TypedValue,
};

const OBSERVERS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000951","name":"Scope Damage Watcher","layout":"normal","mana_cost":"{B}","type_line":"Enchantment","oracle_text":"Whenever you're dealt damage, sacrifice that many nontoken permanents. If you can't, you lose the game."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000952","name":"Scope Land Watcher","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"Whenever you play a land, if it wasn't the first land you played this turn, this enchantment deals 1 damage to you."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000953","name":"Scope Tap Watcher","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"Whenever this land becomes tapped, it deals 1 damage to you."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000954","name":"Scope Upkeep Watcher","layout":"normal","mana_cost":"{U}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay {U}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000955","name":"Scope Damage Historian","layout":"normal","mana_cost":"{B}","type_line":"Creature — Vampire","oracle_text":"Whenever a creature dealt damage by this creature this turn dies, put a +1/+1 counter on this creature.","power":"4","toughness":"4"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000956","name":"Scope Lifelink Source","layout":"normal","mana_cost":"{W}","type_line":"Creature","oracle_text":"Lifelink","keywords":["Lifelink"],"power":"2","toughness":"2"}"#,
);

fn board(suffix: u16) -> (MagicEngine, FlowAddress, ObjectId, ObjectId) {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{OBSERVERS}"))
        .expect("ordinary observation definitions");
    let oracle = format!("00000000-0000-4000-8000-{suffix:012}");
    let definition = pack.id_for_oracle(&oracle).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"observe-scope-01"),
        [31; 32],
        pack,
        [
            (PlayerId(1), vec![definition; 2]),
            (PlayerId(2), vec![definition; 2]),
        ],
        2,
    )
    .unwrap();
    let parent = engine.state.active_flow_address();
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let a = move_card(&mut engine, hand[0], ZoneKind::Battlefield);
    select_child(&mut engine);
    let b = move_card(&mut engine, hand[1], ZoneKind::Battlefield);
    (engine, parent, a, b)
}

fn damage(assignments: impl IntoIterator<Item = (ObjectId, DamageRecipient)>) -> DamageEvent {
    DamageEvent {
        results: Vec::new(),
        assignments: assignments
            .into_iter()
            .map(|(source, recipient)| DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![recipient],
                exceptions: crate::state::DamageExceptions::default(),
            })
            .collect(),
        prevention: Vec::new(),
    }
}

fn assert_parent_waits(engine: &MagicEngine, parent: FlowAddress, source: ObjectId) {
    let parent_query = RulesQuery::for_engine_flow(engine, parent).unwrap();
    let pending = &parent_query.active_flow().pending_triggers;
    assert_eq!(pending.len(), 1);
    assert_eq!(
        pending[0].origin.source(),
        Some(&ObjectReference::Live(source))
    );
    assert!(
        parent_query
            .objects_in(parent_query.location(ZoneKind::Stack, None))
            .is_empty()
    );
    assert_eq!(
        engine.state.scheduler.active,
        engine.rules_query().address()
    );
    assert_ne!(engine.state.scheduler.active, parent);
}

#[test]
fn damage_observation_disambiguates_the_same_player_in_parent_and_child() {
    damage_triggers::attached_recipient_tests::elder_mastery_oracle_text_compiles_as_a_supported_aura();
    damage_triggers::attached_recipient_tests::venomous_fangs_oracle_text_compiles_as_a_supported_aura();
    damage_triggers::attached_recipient_tests::enchanted_creature_damage_captures_the_attached_recipient();
    damage_triggers::source_damage_triggers_once_per_event_only_for_positive_received_damage();
    let (base, parent, a, b) = board(951);
    let child = base.state.active_flow_address();
    let damage = damage(
        [(a, parent, 2), (b, child, 5)].map(|(source, address, amount)| {
            (
                source,
                DamageRecipient::Player {
                    game: address.game,
                    player: PlayerId(1),
                    amount: amount.into(),
                },
            )
        }),
    );
    for (query, source, amount) in [
        (RulesQuery::for_engine_flow(&base, parent).unwrap(), a, 2),
        (base.rules_query(), b, 5),
    ] {
        let mut observed = Vec::new();
        damage_triggers::collect(
            query,
            &damage,
            &std::collections::BTreeMap::default(),
            base.state.next_event,
            &mut observed,
        )
        .unwrap();
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].address, query.address());
        assert_eq!(observed[0].source, ObjectReference::Live(source));
        assert_eq!(
            observed[0].captured,
            vec![TypedValue::Integer(amount.into())]
        );
    }
    let mut results = Vec::new();
    for mode in [ExecutionMode::Checked, ExecutionMode::Production] {
        let mut engine = base.clone();
        engine.set_execution_mode(mode);
        committed(&engine.commit(
            meta(&engine, PlayerId(1), 10),
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::DamageDealt(damage.clone())],
        ));
        assert_parent_waits(&engine, parent, a);
        let parent_query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
        assert_eq!(parent_query.player(PlayerId(1)).unwrap().life.get(), 18);
        assert_eq!(
            parent_query.active_flow().pending_triggers[0].captured,
            vec![TypedValue::Integer(2.into())]
        );
        assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 15);
        assert_eq!(engine.stack_objects().len(), 1);
        let ObjectRole::StackAbility(ability) = &engine
            .state
            .objects()
            .get(engine.stack_objects()[0])
            .unwrap()
            .role
        else {
            panic!("child trigger");
        };
        assert_eq!(ability.source, ObjectReference::Live(b));
        assert_eq!(ability.captured, vec![TypedValue::Integer(5.into())]);
        let replayed =
            MagicEngine::production_replay(base.state.clone(), engine.batches()).unwrap();
        assert_eq!(replayed, engine.state);
        assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
        results.push((engine.state, engine.batches));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn parent_land_play_observation_waits_without_using_child_turn_usage() {
    let (mut engine, parent, a, _) = board(952);
    let mut before = RulesQuery::for_engine_flow(&engine, parent)
        .unwrap()
        .player(PlayerId(1))
        .unwrap()
        .turn_usage
        .clone();
    for count in 1..=2 {
        let mut after = before.clone();
        after.lands_played = count.into();
        committed(&engine.commit(
            meta(&engine, PlayerId(1), u64::try_from(count).unwrap()),
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::TurnUsageChanged {
                game: parent.game,
                player: PlayerId(1),
                before,
                after: after.clone(),
            }],
        ));
        before = after;
    }
    assert_parent_waits(&engine, parent, a);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().turn_usage.lands_played,
        GameInt::ZERO
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn tap_observation_requires_the_sources_game_and_excludes_phased_out_cards() {
    let (mut engine, parent, a, _) = board(953);
    let ObjectRole::Permanent(before) = &engine.state.objects().get(a).unwrap().role else {
        panic!("parent land");
    };
    let before = before.clone();
    let mut after = before.clone();
    after.tapped = true;
    let mut observed = Vec::new();
    let observation = permanent_tap_triggers::TapObservation {
        object: a,
        before: &before,
        after: &after,
        caused_by: engine.state.next_event,
        declaration: false,
        pending: None,
    };
    assert_eq!(
        permanent_tap_triggers::collect_in_flow(engine.rules_query(), &observation, &mut observed),
        Err(crate::EngineFault::Characteristics)
    );
    assert!(observed.is_empty());
    let query = RulesQuery::for_engine_flow(&engine, parent).unwrap();
    permanent_tap_triggers::collect_in_flow(query, &observation, &mut observed).unwrap();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].address, parent);
    observed.clear();
    let mut phased = after.clone();
    phased.phased_out = true;
    permanent_tap_triggers::collect_in_flow(
        query,
        &permanent_tap_triggers::TapObservation {
            after: &phased,
            ..observation
        },
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::PermanentChanged {
            object: a,
            before,
            after,
            tapped_by: None,
        }],
    ));
    assert_parent_waits(&engine, parent, a);
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn boundary_observation_uses_the_explicit_game_without_retargeting_the_scheduler() {
    let (mut engine, parent, a, b) = board(954);
    let child = engine.state.active_flow_address();
    let transition = crate::game::boundary::BoundaryTransition {
        occurrences: smallvec::smallvec![crate::game::boundary::BoundaryOccurrence {
            edge: crate::game::boundary::BoundaryEdge::Start,
            part: crate::state::ScheduledPart::Step(StepKind::Upkeep),
            turn: TurnId(1),
            active_player: Some(PlayerId(1)),
        }],
    };
    for (query, source) in [
        (RulesQuery::for_engine_flow(&engine, parent).unwrap(), a),
        (engine.rules_query(), b),
    ] {
        let mut observed = Vec::new();
        triggers::collect_boundary_triggers(
            query,
            triggers::BoundaryTriggerObservation {
                transition: &transition,
                caused_by: engine.state.next_event,
                turn_start: None,
            },
            &mut observed,
        )
        .unwrap();
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].address, query.address());
        assert_eq!(observed[0].source, ObjectReference::Live(source));
    }
    let ObjectRole::Permanent(permanent) = &mut engine.state.objects_mut().get_mut(b).unwrap().role
    else {
        panic!("child permanent");
    };
    permanent.phased_out = true;
    let mut observed = Vec::new();
    triggers::collect_boundary_triggers(
        engine.rules_query(),
        triggers::BoundaryTriggerObservation {
            transition: &transition,
            caused_by: engine.state.next_event,
            turn_start: None,
        },
        &mut observed,
    )
    .unwrap();
    assert!(observed.is_empty());
    assert_eq!(engine.state.active_flow_address(), child);
    end_step_death_history_condition_observes_a_creature_death_in_its_flow();
}

fn end_step_death_history_condition_observes_a_creature_death_in_its_flow() {
    const OSAI: &str = "65b7a7ca-0e39-4612-9bcd-743bf903544a";
    const VICTIM: &str = "00000000-0000-4000-8000-000000009981";
    let source = concat!(
        r#"{"oracle_id":"65b7a7ca-0e39-4612-9bcd-743bf903544a","name":"Osai Vultures","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Bird","oracle_text":"Flying\nAt the beginning of each end step, if a creature died this turn, put a carrion counter on this creature.\nRemove two carrion counters from this creature: This creature gets +1/+1 until end of turn.","power":"1","toughness":"1","keywords":["Flying"]}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009981","name":"Death History Victim","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"","power":"1","toughness":"1"}"#,
    );
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{source}")).expect("card pack");
    let osai = pack.id_for_oracle(OSAI).expect("Osai Vultures definition");
    let victim_definition = pack.id_for_oracle(VICTIM).expect("victim definition");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"death-history-01"),
        [31; 32],
        pack,
        [
            (PlayerId(1), vec![osai]),
            (PlayerId(2), vec![victim_definition]),
        ],
        1,
    )
    .expect("engine");
    let vultures = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, OSAI);
    let vultures = move_card(&mut engine, vultures, ZoneKind::Battlefield);
    let victim = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, VICTIM);
    let victim = move_card(&mut engine, victim, ZoneKind::Battlefield);
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(2)));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            victim,
            engine.state.active_game_id(),
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("creature death");
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 1),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    let transition = crate::game::boundary::BoundaryTransition {
        occurrences: smallvec::smallvec![crate::game::boundary::BoundaryOccurrence {
            edge: crate::game::boundary::BoundaryEdge::Start,
            part: crate::state::ScheduledPart::Step(StepKind::End),
            turn: engine.active_flow().turn.turn,
            active_player: Some(PlayerId(1)),
        }],
    };
    let mut observed = Vec::new();
    triggers::collect_boundary_triggers(
        engine.rules_query(),
        triggers::BoundaryTriggerObservation {
            transition: &transition,
            caused_by: engine.state.next_event,
            turn_start: None,
        },
        &mut observed,
    )
    .expect("end-step trigger collection");
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].source, ObjectReference::Live(vultures));
}

fn lifelink_reads_only_assignments_in_its_game() {
    let (engine, parent, a, b) = board(956);
    let child = engine.state.active_flow_address();
    let event = damage(
        [(a, parent, 2), (b, child, 5)].map(|(source, address, amount)| {
            (
                source,
                DamageRecipient::Player {
                    game: address.game,
                    player: PlayerId(1),
                    amount: amount.into(),
                },
            )
        }),
    );
    for (query, amount) in [
        (RulesQuery::for_engine_flow(&engine, parent).unwrap(), 2),
        (engine.rules_query(), 5),
    ] {
        assert_eq!(
            crate::game::damage_life_gain::amounts(query, &event).unwrap(),
            vec![(PlayerId(1), amount.into())]
        );
    }
}

#[test]
fn damage_history_keeps_each_sources_game_flow_and_turn() {
    lifelink_reads_only_assignments_in_its_game();
    let (mut engine, parent, a, b) = board(955);
    let child = engine.state.active_flow_address();
    engine
        .state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .flows
        .get_mut(parent.flow)
        .unwrap()
        .turn
        .turn = TurnId(8);
    let game = engine.state.instances.get_mut(parent.game).unwrap();
    game.rules_history = game.rules_history.at_turn(&parent.flow, &TurnId(8));
    reset_history(&mut engine);
    let damage = damage([a, b].map(|source| {
        (
            source,
            DamageRecipient::Object {
                object: source,
                amount: 1.into(),
            },
        )
    }));
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 10),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::DamageDealt(damage.clone())],
    ));
    for (query, own, foreign, turn) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            a,
            b,
            TurnId(8),
        ),
        (engine.rules_query(), b, a, engine.active_flow().turn.turn),
    ] {
        // Each game records its own source's damage, in its own flow and turn.
        let facts = &query.active_game().rules_history.facts;
        assert!(!facts.is_empty());
        assert!(
            facts
                .iter()
                .all(|fact| fact.flow == query.address().flow && fact.turn == turn),
            "{facts:?}"
        );
        assert!(damage_history::matches(
            query,
            &ObjectReference::Live(own),
            &ObjectReference::Live(own)
        ));
        assert!(!damage_history::matches(
            query,
            &ObjectReference::Live(foreign),
            &ObjectReference::Live(foreign)
        ));
    }
    assert_eq!(engine.state.active_flow_address(), child);
    let replayed =
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap();
    assert_eq!(replayed, engine.state);
    assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
}
