use super::*;
use crate::state::{RelationEndpoint, RelationKind, RelationState};

const COFFIN: &str = "05f20087-416f-4928-a0ab-6d0d2ca2ad05";
const AURA: &str = "00000000-0000-4000-8000-000000000186";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"05f20087-416f-4928-a0ab-6d0d2ca2ad05","name":"Tawnos's Coffin","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000186","name":"Test Flight","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1.","keywords":["Enchant"],"produced_mana":null}"#,
    )
}

fn setup() -> (MagicEngine, Driver, ObjectId, ObjectId, ObjectId) {
    let pack = CardPack::from_json_lines(&cards()).expect("linked-exile pack");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let coffin_definition = pack.id_for_oracle(COFFIN).expect("Coffin");
    let aura_definition = pack.id_for_oracle(AURA).expect("Aura");
    let creature_definition = pack.id_for_oracle(BEARS).expect("Bears");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"linked-exile-001"),
        [11; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![forest, coffin_definition, aura_definition],
            ),
            (PlayerId(2), vec![forest, forest, creature_definition]),
        ],
        3,
    )
    .expect("linked-exile game");
    let old_coffin = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, COFFIN);
    let old_aura = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
    let old_creature = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BEARS);
    let requests = [
        (old_coffin, PlayerId(1)),
        (old_aura, PlayerId(1)),
        (old_creature, PlayerId(2)),
    ]
    .map(|(object, controller)| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(controller, engine.state.next_timestamp, false),
        )
    });
    let batch = engine.zone_batch(&requests).expect("battlefield batch");
    let successors = batch
        .transitions
        .iter()
        .map(|transition| transition.successors[0].object.id)
        .collect::<Vec<_>>();
    let (coffin, aura, creature) = (successors[0], successors[1], successors[2]);
    let relation = engine
        .state
        .relations()
        .next_ids_with_limit(1, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .expect("attachment identity")[0];
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(2),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(997)),
        vec![
            MagicEventKind::ZoneChanged(batch),
            MagicEventKind::RelationCreated(RelationState {
                id: relation,
                game: engine.state.root_game,
                kind: RelationKind::Attachment,
                from: RelationEndpoint::Object(aura),
                to: RelationEndpoint::Object(creature),
                source: RulesSource::Object(ObjectReference::Live(aura)),
                created_at: engine.state.next_timestamp,
                duration: Duration::WhileSource(ObjectReference::Live(aura)),
            }),
        ],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine
        .state
        .objects_mut()
        .get_mut(creature)
        .expect("creature")
        .counters
        .insert(crate::game::PLUS_ONE_PLUS_ONE_COUNTER, CheckedI64::new(3));
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player one")
        .unlimited_mana = true;
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new(), coffin, aura, creature)
}

fn activate_and_resolve(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    coffin: ObjectId,
    creature: ObjectId,
) {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: coffin,
                ability_ordinal: 1,
            },
        },
        "activate linked exile".to_owned(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("linked-exile target choice: {outcome:?}")
    };
    driver.commit(
        engine,
        PlayerId(1),
        decision
            .choose_single(Target::Object(creature))
            .expect("creature target"),
    );
    driver.pass_window(engine);
}

fn assert_returned(engine: &MagicEngine, original_creature: ObjectId, original_aura: ObjectId) {
    assert!(engine.state.objects().get(original_creature).is_none());
    assert!(engine.state.objects().get(original_aura).is_none());
    let creature = object_in(engine, None, ZoneKind::Battlefield, BEARS);
    let aura = object_in(engine, None, ZoneKind::Battlefield, AURA);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(creature).unwrap().role
    else {
        panic!("returned creature permanent")
    };
    assert!(permanent.tapped);
    assert_eq!(
        engine
            .state
            .objects()
            .get(creature)
            .unwrap()
            .counters
            .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER),
        Some(&CheckedI64::new(3))
    );
    assert!(engine.state.relations().iter().any(|(_, relation)| {
        relation.kind == RelationKind::Attachment
            && relation.from == RelationEndpoint::Object(aura)
            && relation.to == RelationEndpoint::Object(creature)
    }));
}

#[test]
fn linked_exile_restores_primary_counters_and_attached_auras_when_source_untaps() {
    let (mut engine, mut driver, coffin, aura, creature) = setup();
    let initial = engine.state.clone();
    activate_and_resolve(&mut engine, &mut driver, coffin, creature);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len()
            >= 2
    );

    let ObjectRole::Permanent(before) = &engine.state.objects().get(coffin).unwrap().role else {
        panic!("coffin permanent")
    };
    let mut after = before.clone();
    after.set_tapped(false, engine.state.next_timestamp);
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(driver.next_command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(996)),
        vec![MagicEventKind::PermanentChanged {
            object: coffin,
            before: before.clone(),
            after,
            tapped_by: None,
        }],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_returned(&engine, creature, aura);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("linked-exile replay"),
        engine.state
    );
}

#[test]
fn linked_exile_returns_the_group_when_source_leaves_the_battlefield() {
    crate::game::linked_exile::planeswalker_tests::temporary_exile_return_sets_initial_planeswalker_loyalty();
    let (mut engine, mut driver, coffin, aura, creature) = setup();
    let initial = engine.state.clone();
    activate_and_resolve(&mut engine, &mut driver, coffin, creature);
    let request = ZoneChangeRequest::move_to(
        coffin,
        engine.state.root_game,
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).expect("source departure");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(driver.next_command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(995)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_returned(&engine, creature, aura);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("departure replay"),
        engine.state
    );
}
