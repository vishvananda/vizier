use super::{
    MagicCommand, MagicEngine, MagicOutcome, Target, source_counter,
    test_support::{self, Driver},
};
use crate::state::{
    EffectKind, ObjectReference, ObjectRole, RuleTag, RulesSource, StepKind, ZoneKind,
};
use vizier_content_magic::{BasicLandType, CounterKind};
use vizier_content_magic_compiler::CardCompilerInput;
use vizier_core::{MatchId, ObjectId, PlayerId};

const MARKER: &str = "00000000-0000-4000-8000-000000000952";

fn board(counter: CounterKind, land: BasicLandType) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let counter_article = counter.source_article();
    let counter = counter.source_name();
    let land = land.oracle_name();
    let land_article = if land == "Island" { "an" } else { "a" };
    let row = format!(
        r#"{{"oracle_id":"{MARKER}","name":"Generic Land Marker","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{0}}: Put {counter_article}{counter} counter on target non-{land} land. That land is {land_article} {land} for as long as it has {counter_article}{counter} counter on it. Activate only during your upkeep.\nWhen this artifact is put into a graveyard from the battlefield, at the beginning of each of your upkeeps for the rest of the game, remove all {counter} counters from a land that {counter_article}{counter} counter was put onto with this artifact but that {counter_article}{counter} counter has not been removed from with this artifact."}}"#
    );
    let marker = CardCompilerInput::Oracle(serde_json::from_str(&row).unwrap());
    let basics = ["Swamp", "Island"].into_iter().enumerate().map(|(i, name)| {
        let id = 953 + i;
        format!(r#"{{"oracle_id":"00000000-0000-4000-8000-{id:012}","name":"{name}","layout":"normal","type_line":"Basic Land — {name}","oracle_text":""}}"#)
    }).collect::<Vec<_>>().join("\n");
    let inputs = test_support::CARDS
        .lines()
        .chain(basics.lines())
        .filter(|line| !line.is_empty())
        .map(|line| CardCompilerInput::Oracle(serde_json::from_str(line).unwrap()))
        .chain([marker])
        .collect();
    let pack = crate::CardPack::from_compiler_inputs(inputs).unwrap();
    let (mut engine, _, mut driver, first, _) = test_support::setup_battlefield_with_pack(
        MatchId([98; 16]),
        pack,
        &[MARKER, test_support::MOUNTAIN],
        &[],
    );
    // Reserve draws for two turn cycles through the production zone reducer.
    let forests = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == engine.pack.id_for_name("Forest"))
        .collect::<Vec<_>>();
    for (index, forest) in forests.into_iter().enumerate() {
        let owner = engine.owner(forest).unwrap();
        test_support::move_to_zone(
            &mut engine,
            forest,
            ZoneKind::Library,
            Some(owner),
            ObjectRole::ZoneCard,
            700 + u64::try_from(index).unwrap(),
        );
    }
    if engine.active_flow().turn.step != Some(StepKind::Upkeep) {
        driver.finish_turn(&mut engine);
        driver.finish_turn(&mut engine);
    }
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    (engine, driver, first[0], first[1])
}

fn activate(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    source: ObjectId,
    target: ObjectId,
) -> crate::state::StackAbilityState {
    let ability = start_placement(engine, driver, source, target);
    driver.resolve(engine);
    ability
}

fn start_placement(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    source: ObjectId,
    target: ObjectId,
) -> crate::state::StackAbilityState {
    let ordinal = engine
        .pack
        .activated_ability_definitions(engine.card_definition(source).unwrap())[0]
        .ordinal;
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choice: {outcome:?}");
    };
    driver.commit(
        engine,
        PlayerId(1),
        decision.choose_single(Target::Object(target)).unwrap(),
    );
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(*stack.last().unwrap())
        .unwrap()
        .role
    else {
        panic!("activated ability");
    };
    ability.as_ref().clone()
}

#[test]
fn marked_land_registers_before_the_first_placement_resolves() {
    let (mut engine, mut driver, source, target) = board(CounterKind::Mire, BasicLandType::Swamp);
    let placement = start_placement(&mut engine, &mut driver, source, target);
    test_support::move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    driver.resolve(&mut engine);
    let registration = |engine: &MagicEngine| {
        engine.state.active_effects().find_map(|(_,effect)|{
        matches!(&effect.kind,EffectKind::DelayedTrigger(delayed) if delayed.event_kind==super::marked_land::COUNTER_CLEANUP_UPKEEP).then_some(effect.captured.len())
    })
    };
    assert_eq!(registration(&engine), Some(1));
    driver.resolve(&mut engine);
    assert_eq!(registration(&engine), Some(2));
    assert_type(&engine, target, BasicLandType::Swamp);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
        panic!("missing delayed choice {outcome:?}");
    };
    driver.commit(&mut engine, PlayerId(1), choice.choose(target).unwrap());
    assert_eq!(registration(&engine), Some(1));
    assert_type(&engine, target, BasicLandType::Mountain);
    // Placement history must outlive the first real removal.
    let mut ids = engine.state.effects().next_ids(2).unwrap().into_iter();
    let events = super::marked_land::mark_mutations(
        &engine,
        &mut ids,
        &placement,
        &crate::state::TargetRef::Object(target),
        CounterKind::Mire,
        BasicLandType::Swamp,
    )
    .unwrap();
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, crate::state::MagicEventKind::EffectChanged { .. }))
    );
}

fn assert_type(engine: &MagicEngine, target: ObjectId, land: BasicLandType) {
    let characteristics = engine.current_characteristics(target).unwrap();
    let subtype = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for(land.oracle_name())
        .unwrap();
    assert!(
        characteristics.type_line.subtypes.contains(&subtype),
        "expected {land:?}: {characteristics:?}"
    );
    for other in BasicLandType::ALL
        .into_iter()
        .filter(|other| *other != land)
    {
        if let Some(other) = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(other.oracle_name())
        {
            assert!(!characteristics.type_line.subtypes.contains(&other));
        }
    }
}

fn change(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    target: ObjectId,
    counter: CounterKind,
    amount: i64,
) {
    let mut events = Vec::new();
    source_counter::change(
        &*engine,
        &ObjectReference::Live(target),
        counter.runtime_tag(),
        amount,
        &mut events,
    )
    .unwrap();
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(997)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

#[test]
fn marked_land_counter_removal_expires_type_without_reactivation() {
    for (counter, land) in [
        (CounterKind::Mire, BasicLandType::Swamp),
        (CounterKind::Charge, BasicLandType::Forest),
        (CounterKind::Ice, BasicLandType::Island),
    ] {
        let (mut engine, mut driver, source, target) = board(counter, land);
        activate(&mut engine, &mut driver, source, target);
        assert_type(&engine, target, land);
        change(&mut engine, &mut driver, target, counter, 1);
        change(&mut engine, &mut driver, target, counter, -1);
        assert_type(&engine, target, land);
        change(&mut engine, &mut driver, target, counter, -1);
        assert_type(&engine, target, BasicLandType::Mountain);
        change(&mut engine, &mut driver, target, counter, 1);
        assert_type(&engine, target, BasicLandType::Mountain);
    }
}

pub(in crate::game) fn pending_cleanup(
    counter: CounterKind,
    land: BasicLandType,
    mixed: bool,
) -> (MagicEngine, Driver, ObjectId) {
    let (mut engine, mut driver, source, target) = board(counter, land);
    let ability = activate(&mut engine, &mut driver, source, target);
    if mixed {
        // A second typed IR consumer on the same source marks the same land.
        let mut ids = engine.state.effects().next_ids(2).unwrap().into_iter();
        let events = super::marked_land::mark_mutations(
            &engine,
            &mut ids,
            &ability,
            &crate::state::TargetRef::Object(target),
            CounterKind::Ice,
            BasicLandType::Island,
        )
        .unwrap();
        let outcome = engine.commit(
            driver.meta(&engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(997)),
            events,
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        driver.next_command += 1;
    }
    test_support::move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    assert_type(
        &engine,
        target,
        if mixed { BasicLandType::Island } else { land },
    );
    driver.resolve(&mut engine);
    assert!(engine.state.active_effects().any(|(_, effect)| matches!(&effect.kind,
        EffectKind::DelayedTrigger(delayed) if delayed.event_kind == super::marked_land::COUNTER_CLEANUP_UPKEEP)));
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    (engine, driver, target)
}

fn cleanup_lifecycle(counter: CounterKind, land: BasicLandType, mixed: bool) -> MagicEngine {
    let (mut engine, mut driver, target) = pending_cleanup(counter, land, mixed);
    let outcome = driver.pass_holder(&mut engine);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("cleanup choice: {outcome:?}");
    };
    driver.commit(&mut engine, PlayerId(1), decision.choose(target).unwrap());
    let remaining = if mixed {
        BasicLandType::Island
    } else {
        BasicLandType::Mountain
    };
    assert_type(&engine, target, remaining);
    assert!(
        !engine
            .state
            .objects()
            .get(target)
            .unwrap()
            .counters
            .contains_key(&source_counter::kind_id(counter))
    );
    change(&mut engine, &mut driver, target, counter, 1);
    assert_type(&engine, target, remaining);
    if mixed {
        change(&mut engine, &mut driver, target, CounterKind::Ice, -1);
    }
    assert_type(&engine, target, BasicLandType::Mountain);
    engine
}

#[test]
fn marked_land_cleanup_survives_source_departure_and_uses_typed_counter() {
    for (counter, land) in [
        (CounterKind::Mire, BasicLandType::Swamp),
        (CounterKind::Charge, BasicLandType::Forest),
    ] {
        for mixed in [false, true] {
            cleanup_lifecycle(counter, land, mixed);
        }
    }
}

#[test]
fn marked_land_zero_counter_choice_remains_eligible_next_upkeep() {
    let (mut engine, mut driver, target) =
        pending_cleanup(CounterKind::Mire, BasicLandType::Swamp, false);
    change(&mut engine, &mut driver, target, CounterKind::Mire, -1);
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("cleanup choice: {outcome:?}");
    };
    driver.commit(&mut engine, PlayerId(1), decision.choose(target).unwrap());
    change(&mut engine, &mut driver, target, CounterKind::Mire, 1);
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("recurring cleanup choice: {outcome:?}");
    };
    driver.commit(&mut engine, PlayerId(1), decision.choose(target).unwrap());
    assert!(
        !engine
            .state
            .objects()
            .get(target)
            .unwrap()
            .counters
            .contains_key(&source_counter::kind_id(CounterKind::Mire))
    );
}

#[test]
fn marked_land_does_not_follow_a_returned_land_incarnation() {
    let (mut engine, mut driver, source, target) = board(CounterKind::Mire, BasicLandType::Swamp);
    activate(&mut engine, &mut driver, source, target);
    let role = engine.state.objects().get(target).unwrap().role.clone();
    test_support::move_to_zone(
        &mut engine,
        target,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        901,
    );
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let successor = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == engine.pack.id_for_name("Mountain"))
        .unwrap();
    test_support::move_to_zone(
        &mut engine,
        successor,
        ZoneKind::Battlefield,
        None,
        role,
        902,
    );
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let returned = *battlefield
        .iter()
        .find(|object| engine.card_definition(**object) == engine.pack.id_for_name("Mountain"))
        .unwrap();
    assert_ne!(returned, target);
    assert_type(&engine, returned, BasicLandType::Mountain);
    change(&mut engine, &mut driver, returned, CounterKind::Mire, 1);
    assert_type(&engine, returned, BasicLandType::Mountain);
}

#[test]
fn marked_land_compatibility_replays_cleanup_lifecycle() {
    let engine = cleanup_lifecycle(CounterKind::Charge, BasicLandType::Forest, true);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}
