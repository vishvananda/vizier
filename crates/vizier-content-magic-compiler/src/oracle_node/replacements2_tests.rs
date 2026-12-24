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
