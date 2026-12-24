use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::game::{MagicCommand, MagicEngine, MagicOutcome, Target, TargetSelection};
use crate::state::{ObjectRole, TypedValue, ZoneKind};
use vizier_core::{MatchId, PlayerId};
const STORM: &str = "00000000-0000-4000-8000-00000000b940";
const FILLER: &str = "00000000-0000-4000-8000-00000000b941";
const COUNTER: &str = "00000000-0000-4000-8000-00000000b942";
fn engine(text: &str) -> MagicEngine {
    engine_for_type(text, "Instant")
}

fn engine_for_type(text: &str, type_line: &str) -> MagicEngine {
    engine_with_cost(
        text,
        type_line,
        "{0}",
        "You gain 1 life.",
        "Counter target spell.",
    )
}

fn engine_with_cost(
    text: &str,
    type_line: &str,
    mana_cost: &str,
    prior_text: &str,
    interaction_text: &str,
) -> MagicEngine {
    let cards = [
        serde_json::json!({"oracle_id":STORM,"name":"Generic Storm Spell","layout":"normal","type_line":type_line,"mana_cost":mana_cost,"power":"2","toughness":"3","oracle_text":text,"keywords":["Storm"]}).to_string(),
        serde_json::json!({"oracle_id":FILLER,"name":"Generic Prior Spell","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":prior_text}).to_string(),
        serde_json::json!({"oracle_id":COUNTER,"name":"Generic Counter Spell","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":interaction_text}).to_string(),
    ].join("\n");
    engine_with_card_source_and_opening(
        MatchId([94; 16]),
        &cards,
        &[STORM, FILLER, COUNTER, FILLER, FILLER, STORM],
        &[FILLER, FILLER, FILLER, FILLER, FILLER, FILLER],
        6,
    )
}
fn cast(driver: &mut Driver, engine: &mut MagicEngine, player: PlayerId, oracle: &str) {
    let object = object_in(engine, Some(player), ZoneKind::Hand, oracle);
    driver.commit(engine, player, MagicCommand::CastSpell { object });
}
fn drain(driver: &mut Driver, engine: &mut MagicEngine) {
    while !engine.stack_objects().is_empty() {
        driver.resolve(engine);
    }
}
pub(in crate::game) fn count_is_captured_for_both_players_and_copies_are_not_cast() {
    let mut engine = engine("You gain 3 life.\nStorm");
    let mut driver = Driver::new();
    cast(&mut driver, &mut engine, PlayerId(1), FILLER);
    drain(&mut driver, &mut engine);
    driver.pass_holder(&mut engine);
    cast(&mut driver, &mut engine, PlayerId(2), FILLER);
    drain(&mut driver, &mut engine);
    cast(&mut driver, &mut engine, PlayerId(1), STORM);
    let trigger = engine.stack_objects().last().copied().unwrap();
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(trigger).unwrap().role
    else {
        panic!("storm trigger");
    };
    assert!(matches!(ability.captured.last(), Some(TypedValue::Integer(n)) if n.get() == 2));
    cast(&mut driver, &mut engine, PlayerId(1), FILLER);
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine); // Trigger creates exactly two copies.
    assert_eq!(engine.stack_objects().len(), 3);
    drain(&mut driver, &mut engine);
    assert_eq!(engine.active_game().players[&PlayerId(1)].life.get(), 31);
    assert_eq!(
        engine.active_game().players[&PlayerId(1)]
            .turn_usage
            .spells_cast
            .get(),
        3
    );
    assert_eq!(
        engine.active_game().players[&PlayerId(2)]
            .turn_usage
            .spells_cast
            .get(),
        1
    );
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.active_game().players[&PlayerId(1)]
            .turn_usage
            .spells_cast
            .get(),
        0
    );
    assert_eq!(
        engine.active_game().players[&PlayerId(2)]
            .turn_usage
            .spells_cast
            .get(),
        0
    );
    driver.pass_holder(&mut engine);
    cast(&mut driver, &mut engine, PlayerId(1), STORM);
    driver.pass_window(&mut engine);
    drain(&mut driver, &mut engine);
    assert_eq!(engine.active_game().players[&PlayerId(1)].life.get(), 34);
}
pub(in crate::game) fn zero_prior_casts_and_multiple_storm_instances() {
    for (prior, text, expected) in [
        (false, "You gain 3 life.\nStorm", 23),
        (true, "You gain 3 life.\nStorm\nStorm", 30),
    ] {
        let mut engine = engine(text);
        let mut driver = Driver::new();
        if prior {
            cast(&mut driver, &mut engine, PlayerId(1), FILLER);
            drain(&mut driver, &mut engine);
        }
        cast(&mut driver, &mut engine, PlayerId(1), STORM);
        if let Some(order) = engine.pending_trigger_order_decision() {
            driver.checkpoint(&engine);
            driver.commit(
                &mut engine,
                order.player,
                order.choose(order.candidates.clone()).unwrap(),
            );
        }
        // Each printed instance is independent; spell copies create no triggers.
        let triggers = if prior { 2 } else { 1 };
        for _ in 0..triggers {
            driver.pass_window(&mut engine);
        }
        drain(&mut driver, &mut engine);
        assert_eq!(
            engine.active_game().players[&PlayerId(1)].life.get(),
            expected
        );
    }
}
pub(in crate::game) fn copies_retarget_independently_after_original_is_countered() {
    let mut engine = engine("Target player mills three cards.\nStorm");
    let mut driver = Driver::new();
    cast(&mut driver, &mut engine, PlayerId(1), FILLER);
    drain(&mut driver, &mut engine);
    driver.pass_holder(&mut engine);
    cast(&mut driver, &mut engine, PlayerId(2), FILLER);
    drain(&mut driver, &mut engine);
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, STORM);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        subject,
        Target::Player(PlayerId(2)),
    );
    let spell = engine.stack_objects()[0];
    let counter = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, COUNTER);
    driver.cast_target(&mut engine, PlayerId(1), counter, Target::Object(spell));
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    driver.pass_holder(&mut engine);
    let MagicOutcome::Suspended(pending) = driver.pass_holder(&mut engine) else {
        panic!("copy target decision");
    };
    assert_eq!(pending.groups.len(), 2);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseTargets {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            groups: pending
                .groups
                .iter()
                .enumerate()
                .map(|(i, g)| TargetSelection {
                    group_id: g.id,
                    targets: vec![Target::Player(PlayerId(u32::try_from(i).unwrap() + 1))],
                    divisions: Vec::new(),
                })
                .collect(),
        },
    );
    assert_eq!(engine.stack_objects().len(), 2);
    let targets = engine
        .stack_objects()
        .iter()
        .map(|id| {
            let ObjectRole::Spell(spell) = &engine.state.objects().get(*id).unwrap().role else {
                panic!("copy");
            };
            spell.choices.target_groups[0].targets[0].clone()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        targets,
        vec![
            crate::state::TargetRef::Player(PlayerId(1)),
            crate::state::TargetRef::Player(PlayerId(2))
        ]
    );
}

pub(in crate::game) fn permanent_spell_copies_resolve_without_retriggering_storm() {
    use crate::game::evaluator::RuntimeQueries;
    use crate::game::query::numeric_target_matches;
    use crate::state::ObjectReference;
    use vizier_content_magic::{
        NumberExpr, TargetComparison, TargetNumericComparison, TargetNumericValue, TargetObjectRole,
    };

    let mut engine = engine_with_cost(
        "Storm",
        "Creature",
        "{2}",
        "Add {C}{C}.",
        "Return target creature to its owner's hand.",
    );
    let mut driver = Driver::new();
    cast(&mut driver, &mut engine, PlayerId(1), FILLER);
    drain(&mut driver, &mut engine);
    cast(&mut driver, &mut engine, PlayerId(1), STORM);
    driver.pass_window(&mut engine);
    let stack = engine.stack_objects();
    assert_eq!(stack.len(), 2);
    let bound = |role| TargetNumericComparison {
        role,
        required_types: Vec::new(),
        value: TargetNumericValue::ManaValue,
        comparison: TargetComparison::Equal,
        operand: NumberExpr::Constant(2),
    };
    for &id in stack {
        assert!(!engine.state.objects().get(id).unwrap().is_token());
        assert_eq!(
            engine
                .rules_query()
                .object_is_token(&ObjectReference::Live(id)),
            Some(false)
        );
        assert!(numeric_target_matches(
            engine.rules_query(),
            id,
            &bound(TargetObjectRole::Spell),
            None
        ));
    }
    driver.checkpoint(&engine);
    drain(&mut driver, &mut engine);
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(battlefield.len(), 2);
    assert_eq!(
        battlefield
            .iter()
            .filter(|id| engine.state.objects().get(**id).unwrap().is_token())
            .count(),
        1
    );
    for &id in battlefield {
        let object = engine.state.objects().get(id).unwrap();
        assert_eq!(
            engine
                .rules_query()
                .object_is_token(&ObjectReference::Live(id)),
            Some(object.is_token())
        );
        assert_eq!(
            engine
                .rules_query()
                .object_mana_value(&ObjectReference::Live(id)),
            Some(2)
        );
        assert!(numeric_target_matches(
            engine.rules_query(),
            id,
            &bound(TargetObjectRole::Permanent),
            None
        ));
    }
    assert_eq!(
        engine.active_game().players[&PlayerId(1)]
            .turn_usage
            .spells_cast
            .get(),
        2
    );
    let copied = *battlefield
        .iter()
        .find(|id| engine.state.objects().get(**id).unwrap().is_token())
        .unwrap();
    let lineage = engine
        .state
        .objects()
        .get(copied)
        .unwrap()
        .provenance
        .lineage;
    driver.checkpoint(&engine);
    let bounce = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, COUNTER);
    driver.cast_target(&mut engine, PlayerId(1), bounce, Target::Object(copied));
    drain(&mut driver, &mut engine);
    assert!(
        !engine
            .state
            .objects()
            .iter()
            .any(|(_, object)| object.provenance.lineage == lineage)
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
}
