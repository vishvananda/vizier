use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, RegionKind, Register,
    SelectorKind, ValueType,
};

use super::super::bindings::{Resolution, Scope};
use super::super::body::lower_program;
use super::super::context::{Lowering, NodeCapability};

fn visit() -> Value {
    json!({"instructions": [{"kind":"ForEachPlayer","args":{
        "binding":0,
        "players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}},
        "starting_with":null,"in_chosen_direction":false,
        "body":{"instructions":[
            {"kind":"Effect","args":{"result":0,"operation":{"kind":"RevealUntil","args":{
                "library":{"kind":"Bound","args":0},
                "filter":{"kind":"CardType","args":"Land"},
                "count":{"kind":"Constant","args":1},"at_most":null
            }}}},
            {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Move","args":{
                "objects":{"kind":"InZone","args":{"objects":{"kind":"Observed","args":0},"zone":"Library"}},
                "destination":{"OwnersGraveyard":{"counters":[],"states":[]}},"qualifiers":[]
            }}}}
        ]}
    }}]})
}

fn lower(value: Value, scope: &mut Scope) -> Result<(), super::super::context::Refused> {
    let body: ir::Program = serde_json::from_value(value).unwrap();
    lower_program(&mut Lowering::default(), scope, &body)
}

fn fresh_scope() -> Scope {
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    scope.emitter.begin_body();
    scope
}

fn operations<'a>(body: &'a [Operation], out: &mut Vec<&'a Operation>) {
    for operation in body {
        out.push(operation);
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            operations(then_operations, out);
            operations(else_operations, out);
        } else if let Operation::ForEach {
            operations: body, ..
        }
        | Operation::Simultaneous {
            operations: body, ..
        } = operation
        {
            operations(body, out);
        }
    }
}

fn finish(scope: Scope) -> Program {
    scope.emitter.finish(ProgramKind::TriggerResolution)
}

#[test]
fn ordered_walk_uses_the_visited_library_and_moves_its_revealed_set() {
    let mut scope = fresh_scope();
    lower(visit(), &mut scope).unwrap();
    let program = finish(scope);
    let mut all = Vec::new();
    operations(&program.operations, &mut all);
    let (player, body) = all
        .iter()
        .find_map(|op| {
            if let Operation::ForEach {
                item, operations, ..
            } = op
                && item.value_type == ValueType::Player
            {
                Some((*item, operations.as_slice()))
            } else {
                None
            }
        })
        .expect("ordered player visit");
    let mut inside = Vec::new();
    operations(body, &mut inside);
    let regions: Vec<Register> = inside
        .iter()
        .filter_map(|op| {
            if let Operation::ResolveRegion {
                out,
                kind: RegionKind::Library,
                owner: Some(owner),
            } = op
                && *owner == player
            {
                Some(*out)
            } else {
                None
            }
        })
        .collect();
    let revealed = inside
        .iter()
        .find_map(|op| {
            if let Operation::Select {
                out,
                selector: SelectorKind::TopObjectsThroughMatch,
                inputs,
                ..
            } = op
                && regions.contains(&inputs[0])
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("walk of the visited player's library");
    assert!(inside.iter().any(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::Reveal, inputs } if inputs[0] == revealed)));
    let still_in_library = inside
        .iter()
        .find_map(|op| {
            if let Operation::Select {
                out,
                selector: SelectorKind::ObjectsInSetInRegion,
                inputs,
                ..
            } = op
                && inputs[0] == revealed
                && regions.contains(&inputs[1])
            {
                Some(*out)
            } else {
                None
            }
        })
        .expect("the same revealed cards still in that library");
    assert!(inside.iter().any(|op| matches!(op,
        Operation::ForEach { collection, operations, .. }
            if *collection == still_in_library && operations.iter().any(|op| matches!(op,
                Operation::ProposeEvent { kind: ProposalKind::ZoneMove, .. })))));
}

#[test]
fn ordered_walk_keeps_the_outer_prefix_order_proof() {
    let mut value = visit();
    value["instructions"].as_array_mut().unwrap().insert(
        0,
        json!({
            "kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Draw","args":{
                "players":{"kind":"One","args":{"kind":"AbilityController"}},
                "amount":{"kind":"Constant","args":1}
            }}}
        }),
    );
    let mut scope = fresh_scope();
    lower(value, &mut scope).unwrap();
    let program = finish(scope);
    let mut all = Vec::new();
    operations(&program.operations, &mut all);
    assert!(all.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::TopObjectsThroughMatch,
            ..
        }
    )));

    // An action whose owner bypasses the instruction cursor must still refuse.
    let mut scope = fresh_scope();
    let player = scope.controller();
    let amount = scope.emitter.constant(1);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::MayDrawCards));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::MayDrawCards,
        inputs: vec![player, amount],
        continuation_slot: None,
        item_bound: 1,
    });
    let body: ir::Program = serde_json::from_value(visit()).unwrap();
    let mut lowering = Lowering::default();
    assert!(lower_program(&mut lowering, &mut scope, &body).is_err());
    assert!(lowering.into_refusals().iter().any(|refusal| {
        refusal.capability
            == NodeCapability::Engine("zone order after an earlier instruction of the program")
    }));
}

#[test]
fn ordered_walk_does_not_export_or_rebind_the_visit_receipt() {
    let original = visit();
    let mut wrong_player = original.clone();
    wrong_player["instructions"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]
        ["library"]["args"] = json!(1);
    assert!(lower(wrong_player, &mut fresh_scope()).is_err());

    let mut wrong_result = original.clone();
    wrong_result["instructions"][0]["args"]["body"]["instructions"][1]["args"]["operation"]["args"]
        ["objects"]["args"]["objects"]["args"] = json!(1);
    assert!(lower(wrong_result, &mut fresh_scope()).is_err());

    let mut escaped = original;
    let outside_move = escaped["instructions"][0]["args"]["body"]["instructions"][1].clone();
    escaped["instructions"]
        .as_array_mut()
        .unwrap()
        .push(outside_move);
    assert!(lower(escaped, &mut fresh_scope()).is_err());
}
