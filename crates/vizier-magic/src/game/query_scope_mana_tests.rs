use super::*;
use crate::game::{command::ManaActivationObservation, mana_activation_triggers};
use crate::state::{CommittedEvent, ManaKind, TypedValue};

const HAUNTING: &str = "00000000-0000-4000-8000-000000000956";
const DEVICE: &str = "00000000-0000-4000-8000-000000000957";
const FLARE: &str = "00000000-0000-4000-8000-000000000958";
const SELF: &str = "00000000-0000-4000-8000-000000000959";
const MANA_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000956","name":"Scope Activation Watcher","layout":"normal","mana_cost":"{B}","type_line":"Enchantment","oracle_text":"Whenever an artifact becomes tapped or a player activates an artifact's ability without {T} in its activation cost, this enchantment deals 1 damage to that artifact's controller."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000957","name":"Scope Mana Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Sacrifice this artifact: Add {C}{C}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000958","name":"Scope Mana Multiplier","layout":"normal","mana_cost":"{R}","type_line":"Enchantment","oracle_text":"Whenever a player taps a land for mana, that player adds one mana of any type that land produced."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000959","name":"Scope Self Pain Land","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Add {G} or {W}. This land deals 1 damage to you.","keywords":[],"produced_mana":["C","G","W"]}"#,
);

fn board(watcher: &str, source: &str) -> (MagicEngine, FlowAddress, [ObjectId; 2], [ObjectId; 2]) {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{MANA_CARDS}")).unwrap();
    let deck = [watcher, watcher, source, source].map(|oracle| pack.id_for_oracle(oracle).unwrap());
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"mana-scope-test1"),
        [31; 32],
        pack,
        [(PlayerId(1), deck.to_vec()), (PlayerId(2), deck.to_vec())],
        4,
    )
    .unwrap();
    let parent = engine.state.active_flow_address();
    let pairs: [(ObjectId, ObjectId); 2] = std::array::from_fn(|index| {
        let w = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, watcher);
        let s = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, source);
        if index == 1 {
            select_child(&mut engine);
        }
        (
            move_card(&mut engine, w, ZoneKind::Battlefield),
            move_card(&mut engine, s, ZoneKind::Battlefield),
        )
    });
    (
        engine,
        parent,
        pairs.map(|pair| pair.0),
        pairs.map(|pair| pair.1),
    )
}

fn activation(source: ObjectId) -> ManaAbilityActivation {
    ManaAbilityActivation {
        source,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    }
}

fn collect(
    engine: &MagicEngine,
    address: FlowAddress,
    source: ObjectId,
    events: &[CommittedEvent],
) -> Result<Vec<crate::game::triggers::ObservedTrigger>, crate::EngineFault> {
    let mut observed = Vec::new();
    mana_activation_triggers::collect(
        &engine.state,
        engine.query_environment(),
        &[ManaActivationObservation {
            address,
            player: PlayerId(1),
            activation: activation(source),
        }],
        events,
        &mut observed,
    )?;
    Ok(observed)
}

#[test]
fn nontap_activation_correlates_mana_events_by_game_and_player() {
    let (mut engine, parent, watchers, sources) = board(HAUNTING, DEVICE);
    let child = engine.state.active_flow_address();
    // Event correlation is independent of how much mana changed.
    committed(
        &engine.commit(
            meta(&engine, PlayerId(1), 10),
            RulesSource::Rule(RuleTag(998)),
            [parent, child]
                .map(|address| MagicEventKind::ManaChanged {
                    game: address.game,
                    player: PlayerId(1),
                    before: Vec::new(),
                    after: Vec::new(),
                })
                .to_vec(),
        ),
    );
    let events = &engine.batches().last().unwrap().events;
    for (address, watcher, source) in [
        (parent, watchers[0], sources[0]),
        (child, watchers[1], sources[1]),
    ] {
        let observed = collect(&engine, address, source, events).unwrap();
        assert_eq!(observed.len(), 1);
        assert_eq!(observed[0].address, address);
        assert_eq!(observed[0].source, ObjectReference::Live(watcher));
        assert_eq!(observed[0].captured, vec![TypedValue::Player(PlayerId(1))]);
        let cause = events
            .iter()
            .find(|event| {
                matches!(&event.kind,
            MagicEventKind::ManaChanged { game, .. } if *game == address.game)
            })
            .unwrap();
        assert_eq!(observed[0].caused_by, cause.sequence);
        let foreign = events
            .iter()
            .filter(|event| {
                matches!(&event.kind,
            MagicEventKind::ManaChanged { game, .. } if *game != address.game)
            })
            .cloned()
            .collect::<Vec<_>>();
        assert!(
            collect(&engine, address, source, &foreign)
                .unwrap()
                .is_empty()
        );
    }
    assert!(matches!(
        collect(&engine, child, sources[0], events),
        Err(crate::EngineFault::Characteristics)
    ));
}

#[test]
fn sacrificed_mana_source_uses_its_transactions_scoped_departure() {
    let (mut engine, parent, watchers, sources) = board(HAUNTING, DEVICE);
    let child = engine.state.active_flow_address();
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 10),
        MagicCommand::ActivateManaAbility {
            activation: activation(sources[1]),
        },
    ));
    assert!(engine.rules_query().object(sources[1]).is_none());
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        2
    );
    assert_eq!(engine.stack_objects().len(), 1);
    let ObjectRole::StackAbility(trigger) = &engine
        .state
        .objects()
        .get(engine.stack_objects()[0])
        .unwrap()
        .role
    else {
        panic!("activation trigger");
    };
    assert_eq!(trigger.source, ObjectReference::Live(watchers[1]));
    assert_eq!(trigger.captured, vec![TypedValue::Player(PlayerId(1))]);
    assert!(
        RulesQuery::for_engine_flow(&engine, parent)
            .unwrap()
            .active_flow()
            .pending_triggers
            .is_empty()
    );
    let events = &engine.batches().last().unwrap().events;
    assert_eq!(
        collect(&engine, child, sources[1], events).unwrap().len(),
        1
    );
    assert!(matches!(
        collect(&engine, parent, sources[1], events),
        Err(crate::EngineFault::Characteristics)
    ));
    let without_departure = events
        .iter()
        .filter(|event| !matches!(event.kind, MagicEventKind::ZoneChanged(_)))
        .cloned()
        .collect::<Vec<_>>();
    assert!(matches!(
        collect(&engine, child, sources[1], &without_departure),
        Err(crate::EngineFault::Characteristics)
    ));
    let replayed =
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap();
    assert_eq!(replayed, engine.state);
    assert_eq!(replayed.canonical_hash(), engine.state.canonical_hash());
}

#[test]
fn triggered_mana_uses_only_the_selected_games_multiplier() {
    let (mut engine, parent, watchers, sources) = board(FLARE, FOREST);
    let produced = |source| crate::state::ManaUnit {
        kind: ManaKind::Green,
        amount: 1_i64.into(),
        source: ObjectReference::Live(source),
        produced_by: engine.state.next_event,
        restrictions: Vec::new(),
        riders: Vec::new(),
        snow: false,
        cast_only: None,
        expires: crate::state::ManaExpiry::Step,
    };
    for (query, watcher, own, foreign) in [
        (
            RulesQuery::for_engine_flow(&engine, parent).unwrap(),
            watchers[0],
            sources[0],
            sources[1],
        ),
        (engine.rules_query(), watchers[1], sources[1], sources[0]),
    ] {
        let units = mana_activation_triggers::additional_mana_units_for(
            query,
            PlayerId(1),
            activation(own),
            &[produced(own)],
            engine.state.next_event,
            None,
        )
        .unwrap();
        assert_eq!(units.len(), 1);
        assert_eq!(units[0].source, ObjectReference::Live(watcher));
        assert_eq!(units[0].kind, ManaKind::Green);
        assert_eq!(units[0].amount.get(), 1);
        assert_eq!(units[0].produced_by, engine.state.next_event);
        assert_eq!(
            mana_activation_triggers::additional_mana_units_for(
                query,
                PlayerId(1),
                activation(foreign),
                &[produced(foreign)],
                engine.state.next_event,
                None,
            ),
            Err(crate::EngineFault::Characteristics)
        );
    }
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 10),
        MagicCommand::ActivateManaAbility {
            activation: activation(sources[1]),
        },
    ));
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        2
    );
    assert!(
        RulesQuery::for_engine_flow(&engine, parent)
            .unwrap()
            .player(PlayerId(1))
            .unwrap()
            .mana
            .is_empty()
    );
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );

    let (mut self_engine, _, watchers, _) = board(SELF, FOREST);
    committed(&self_engine.submit(
        meta(&self_engine, PlayerId(1), 10),
        MagicCommand::ActivateManaAbility {
            activation: activation(watchers[1]),
        },
    ));
    assert!(self_engine.stack_objects().is_empty());
    assert_eq!(self_engine.player(PlayerId(1)).unwrap().life.get(), 20);
}

#[test]
fn pain_mana_is_immediate_and_resumes_prevention_choices() {
    for shield_count in [0, 1, 2] {
        let (mut engine, _, lands, _) = board(SELF, FOREST);
        let player = PlayerId(1);
        let source = lands[1];
        let program = engine
            .effective_mana_ability_definition(source, 1)
            .unwrap()
            .programs
            .resolution
            .unwrap();
        let mut mutations = Vec::new();
        for (index, id) in engine
            .state
            .effects()
            .next_ids(shield_count)
            .unwrap()
            .into_iter()
            .enumerate()
        {
            mutations.push(
                crate::game::prevention::shield_event(
                    &engine,
                    id,
                    source,
                    player,
                    program,
                    &crate::state::TargetRef::Player(player),
                    i64::try_from(index + 1).unwrap(),
                )
                .unwrap(),
            );
        }
        if !mutations.is_empty() {
            committed(&engine.commit(
                meta(&engine, player, 9),
                RulesSource::Rule(RuleTag(998)),
                mutations,
            ));
        }
        let chosen = ManaAbilityActivation {
            source,
            ability_ordinal: 1,
            mana_kind: Some(ManaKind::Green.into()),
            sacrifice: None,
            counters_removed: None,
        };
        let outcome = engine.submit(
            meta(&engine, player, 10),
            MagicCommand::ActivateManaAbility { activation: chosen },
        );
        if shield_count == 2 {
            let MagicOutcome::SuspendedDamageOrder(choice) = outcome else {
                panic!("prevention order: {outcome:?}")
            };
            assert_eq!(engine.player(player).unwrap().life.get(), 20);
            let mut restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .expect("pending mana damage restores");
            let answer = choice.choose(choice.options[0].id).unwrap();
            let command_meta = meta(&engine, player, 10);
            let outcome = engine.submit(command_meta, answer.clone());
            committed(&outcome);
            assert_eq!(restored.submit(command_meta, answer.clone()), outcome);
            assert_eq!(restored.submit(command_meta, answer), outcome);
            assert_eq!(
                restored.serialization_record(),
                engine.serialization_record()
            );
        } else {
            committed(&outcome);
        }
        assert_eq!(
            engine.player(player).unwrap().life.get(),
            if shield_count == 0 { 19 } else { 20 }
        );
        assert!(engine.stack_objects().is_empty());
        assert_eq!(
            engine
                .player(player)
                .unwrap()
                .mana
                .iter()
                .map(|unit| unit.amount.get())
                .sum::<i64>(),
            1
        );
        assert!(engine.in_flight.is_none());
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}
