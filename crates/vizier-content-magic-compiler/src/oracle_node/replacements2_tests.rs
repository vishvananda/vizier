//! Replacements of one event: an escape entry (rule 702.138c) and the
//! departure of one permanent (rule 614.6).

use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{ActionKind, Operation, ProgramKind, RegionKind, ValueType};

use super::CompilePath;
use super::bindings::{Extent, Resolution, Scope};
use super::context::Lowering;
use super::tests::probe_source;

/// The card that the node compiler makes of one creature line, or `None`
/// when it refuses the line.
fn creature(text: &str) -> Option<crate::CompiledCard> {
    let mut source = probe_source("Creature — Horror", text);
    source.power = Some("3".into());
    source.toughness = Some("3".into());
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    (path == CompilePath::Node).then(|| card.ok()).flatten()
}

#[test]
fn escape_counters_keep_the_cast_condition() {
    let card = creature("Node Probe escapes with two +1/+1 counters on it.").expect("escape entry");
    assert!(
        card.abilities
            .iter()
            .any(|ability| ability.condition_program.is_some()),
        "{card:?}"
    );
}

#[test]
fn tizerus_charger_escape_choice_is_a_conditional_entry_replacement() {
    use vizier_content_magic::CounterKind;
    use vizier_content_magic::entry_counter_choice::{EntryCounterChoice, decode};
    use vizier_rules::{ObjectPredicate, ObjectStateFact};

    let source: crate::CardSource = serde_json::from_value(json!({
        "oracle_id":"8f94754d-fb2a-4634-a1de-049c82fa6f30",
        "name":"Tizerus Charger", "layout":"normal", "mana_cost":"{2}{B}",
        "type_line":"Creature — Pegasus", "power":"3", "toughness":"2",
        "keywords":["Escape"],
        "oracle_text":"Escape—{4}{B}, Exile five other cards from your graveyard. (You may cast this card from your graveyard for its escape cost.)\nThis creature escapes with your choice of a +1/+1 counter or a flying counter on it."
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| decode(&ability.program).unwrap().is_some())
        .expect("entry choice");
    assert_eq!(
        decode(&ability.program).unwrap(),
        Some(EntryCounterChoice {
            count: 1,
            kinds: [CounterKind::PlusOnePlusOne, CounterKind::Flying],
            third: None,
        })
    );
    let condition = ability
        .condition_program
        .as_ref()
        .expect("escape condition");
    assert!(condition.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching {
            predicate: ObjectPredicate::State(ObjectStateFact::Escaped),
            ..
        }
    )));
    assert!(condition.operations.iter().any(|op| matches!(op,
        Operation::If { then_operations, else_operations, .. }
        if then_operations.is_empty() && matches!(else_operations.as_slice(), [Operation::Fail { .. }])
    )));
}

#[test]
fn escape_entry_refuses_another_change() {
    // A granted ability under the same condition has no entry program.
    assert!(
        creature("Node Probe escapes with \"Whenever this creature attacks, draw a card.\"")
            .is_none()
    );
}

/// The actions that "if it would leave the battlefield, exile it instead"
/// lowers to for the creature of an earlier move, or `None` when refused.
fn departure(duration: &Value, destination: &str) -> Option<Vec<ActionKind>> {
    let operation: ir::Operation = serde_json::from_value(json!({
        "kind":"CreateReplacement","args":{
            "event":{"Object":{"event":"LeavesBattlefield","objects":{"kind":"SameObject",
                "args":{"kind":"Result","args":{"result":7,"index":0,"phase":"After"}}}}},
            "limit":"UntilExpired","duration":duration,
            "body":{"instructions":[{"kind":"Effect","args":{"result":8,"operation":{
                "kind":"ModifyEvent","args":{"change":{"SetDestination":destination}}}}}]}
        }
    }))
    .expect("operation");
    let ir::Operation::CreateReplacement {
        event,
        limit,
        duration,
        body,
    } = &operation
    else {
        panic!("replacement")
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        extent: Extent::Whole,
        final_step: true,
        ..Scope::default()
    };
    let arrivals = scope.emitter.register(ValueType::ObjectSet);
    scope
        .moved_objects
        .insert(7, (arrivals, RegionKind::Battlefield));
    super::replacement::create(
        &mut Lowering::default(),
        &mut scope,
        &operation,
        event,
        limit,
        duration,
        body,
    )
    .ok()?;
    let program = scope.emitter.finish(ProgramKind::Resolution);
    Some(
        program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ApplyAction { kind, .. } = operation {
                    Some(*kind)
                } else {
                    None
                }
            })
            .collect(),
    )
}

fn while_on_battlefield(result: u32) -> Value {
    json!({"WhileOnBattlefield":{"kind":"Result",
        "args":{"result":result,"index":0,"phase":"After"}}})
}

#[test]
fn departure_exile_is_one_action_on_the_moved_permanent() {
    assert_eq!(
        departure(&while_on_battlefield(7), "Exile"),
        Some(vec![ActionKind::CreateDepartureExileReplacement])
    );
}

#[test]
fn departure_exile_refuses_other_operands() {
    // Another watched object, another duration and another destination.
    assert_eq!(departure(&while_on_battlefield(6), "Exile"), None);
    assert_eq!(departure(&json!("EndOfTurn"), "Exile"), None);
    assert_eq!(departure(&while_on_battlefield(7), "OwnersHand"), None);
}
