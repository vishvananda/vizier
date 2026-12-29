//! Lantern Flare's two casting forms at the Oracle node boundary.
use super::super::context::Lowering;
use super::super::frame::{self, CastingForm, NodeAbility};
use oracle_ir_grammar::model::ir;
use serde_json::{Value, json};
use vizier_rules::{Operation, Program, ProposalKind, QueryKind};

fn printed() -> crate::CardSource {
    serde_json::from_value(json!({
        "oracle_id":"06a1c404-d76f-4206-8740-7ad7488fac33",
        "name":"Lantern Flare", "layout":"normal", "mana_cost":"{1}{W}",
        "type_line":"Instant", "keywords":["Cleave"],
        "oracle_text":"Cleave {X}{R}{W} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nLantern Flare deals X damage to target creature or planeswalker and you gain X life. [X is the number of creatures you control.]"
    })).unwrap()
}

// The two Spell operands and the alternative cost are the actual CostBranch
// reading of the printed card. Keep this separate from the parser test so the
// lowering owner is also checked when grammar diagnostics change.
fn branch() -> Value {
    let targets = json!([{
        "chooser":null, "constraints":[], "count":{"Exactly":{"kind":"Constant","args":1}},
        "distribute":null, "filter":{"kind":"AnyOf","args":[
            {"kind":"CardType","args":"Creature"}, {"kind":"CardType","args":"Planeswalker"}
        ]}, "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
        "players":null, "slot":0
    }]);
    let count = json!({"kind":"CountObjects","args":{"kind":"Zone","args":{
        "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]},
        "kind":"Permanent", "scope":{"Shared":"Battlefield"}
    }}});
    let spell = |amount: Value| {
        json!({"kind":"Spell","args":{
            "announcement":{"modes":null,"targets":targets.clone()},
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"DealDamage","args":{
                    "additional":[], "amount":amount.clone(), "preventable":true,
                    "recipients":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
                    "rider":null,"source":{"kind":"Source"}
                }}}},
                {"kind":"Effect","args":{"result":u32::MAX-1,"operation":{"kind":"GainLife","args":{
                    "amount":amount,"players":{"kind":"One","args":{"kind":"AbilityController"}}
                }}}}
            ]}
        }})
    };
    json!({"kind":"CostBranch","args":{
        "keyword":"Cleave", "cost":{"parts":[{"ManaWithX":{"mana":["X",{"Color":"Red"},{"Color":"White"}],"x":null}}]},
        "paid":spell(json!({"kind":"AnnouncedX"})), "unpaid":spell(count)
    }})
}

fn lower(value: Value) -> super::super::context::Lowered<NodeAbility> {
    let ability: ir::Ability = serde_json::from_value(value).unwrap();
    frame::lower_ability(&mut Lowering::default(), &ability)
}

fn amount_inputs(program: &Program) -> (vizier_rules::Register, vizier_rules::Register) {
    let amount = |kind| {
        program
            .operations
            .iter()
            .find_map(|op| {
                let Operation::ProposeEvent {
                    kind: actual,
                    inputs,
                } = op
                else {
                    return None;
                };
                if *actual != kind {
                    return None;
                }
                inputs.get(1).copied()
            })
            .unwrap_or_else(|| panic!("missing {kind:?}: {program:?}"))
    };
    (
        amount(ProposalKind::Damage),
        amount(ProposalKind::LifeChange),
    )
}

#[test]
fn flare_real_cost_branch_preserves_both_programs() {
    let NodeAbility::Group(group) = lower(branch()).expect("printed CostBranch") else {
        panic!("expected mechanic group")
    };
    let NodeAbility::Spell(body) = &group.parts[0].ability else {
        panic!("expected spell")
    };
    let forms = body.modes.as_ref().unwrap();
    let Some(CastingForm::Cleave(cost)) = &forms.casting_form else {
        panic!("cleave")
    };
    assert_eq!(
        cost.symbols,
        vec![
            crate::ManaSymbol::Variable,
            crate::ManaSymbol::Kind(crate::ManaKind::Red),
            crate::ManaSymbol::Kind(crate::ManaKind::White)
        ]
    );
    assert_eq!(
        (forms.minimum, forms.maximum, forms.decision.on_resolution),
        (1, 1, false)
    );
    let [normal, paid] = forms.modes.as_slice() else {
        panic!("two forms")
    };
    assert_eq!(normal.targets, paid.targets);
    let [target] = normal.targets.as_slice() else {
        panic!("one target")
    };
    assert_eq!((target.minimum, target.maximum), (1, 1));
    let crate::TargetSpecPredicate::PermanentTypes(types) = &target.predicate else {
        panic!("permanent types")
    };
    assert_eq!(types.len(), 2);
    assert!(types.contains(&crate::PermanentType::Creature));
    assert!(types.contains(&crate::PermanentType::Planeswalker));

    let (damage, life) = amount_inputs(&normal.program);
    for value in [damage, life] {
        assert!(
            normal.program.operations.iter().any(|op| matches!(op,
            Operation::Query { out, kind: QueryKind::ObjectSetSize, .. } if *out == value)),
            "normal amount: {:?}",
            normal.program
        );
    }
    let (damage, life) = amount_inputs(&paid.program);
    let integers: Vec<_> = paid
        .program
        .parameters
        .iter()
        .filter(|p| p.value_type == vizier_rules::ValueType::Int)
        .copied()
        .collect();
    assert_eq!(integers.len(), 1);
    assert_eq!((damage, life), (integers[0], integers[0]));
    assert!(
        !normal
            .program
            .parameters
            .iter()
            .any(|p| p.value_type == vizier_rules::ValueType::Int)
    );
}

#[test]
fn flare_printed_compile_retains_cost_and_two_forms() {
    let source = printed();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    assert_eq!(card.card.faces[0].mana_symbols, ["1", "W"]);
    let choice = card.abilities[0].spec.mode_choice.as_ref().unwrap();
    let cleave = choice.extension.cleave.as_ref().unwrap();
    assert_eq!(
        cleave.mana_cost.symbols,
        vec![
            crate::ManaSymbol::Variable,
            crate::ManaSymbol::Kind(crate::ManaKind::Red),
            crate::ManaSymbol::Kind(crate::ManaKind::White)
        ]
    );
    assert_eq!(choice.modes.len(), 2);
    assert_eq!(card.abilities[0].modes.len(), 2);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn flare_cost_boundary_refuses_defined_and_malformed_x() {
    let original = branch();
    for (name, mana, x) in [
        (
            "defined X",
            json!(["X",{"Color":"Red"},{"Color":"White"}]),
            json!({"kind":"Constant","args":2}),
        ),
        (
            "missing X",
            json!([{"Color":"Red"},{"Color":"White"}]),
            Value::Null,
        ),
        (
            "two X symbols",
            json!(["X","X",{"Color":"Red"},{"Color":"White"}]),
            Value::Null,
        ),
    ] {
        let mut invalid = original.clone();
        invalid["args"]["cost"]["parts"][0]["ManaWithX"]["mana"] = mana;
        invalid["args"]["cost"]["parts"][0]["ManaWithX"]["x"] = x;
        assert!(lower(invalid).is_err(), "accepted {name}");
    }
}

#[test]
fn flare_variable_cleave_refuses_unrelated_forms() {
    let original = branch();
    let mut cases = Vec::new();
    let mut value = original.clone();
    value["args"]["paid"]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["amount"] =
        json!({"kind":"Constant","args":1});
    cases.push(("paid damage ignores X", value));
    let mut value = original.clone();
    value["args"]["paid"]["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"] =
        json!({"kind":"Constant","args":1});
    cases.push(("paid life ignores X", value));
    let mut value = original.clone();
    value["args"]["paid"]["args"]["announcement"]["targets"][0]["filter"] =
        json!({"kind":"CardType","args":"Creature"});
    cases.push(("different announcement", value));
    let mut value = original.clone();
    value["args"]["unpaid"]["args"]["body"]["instructions"][1]["args"]["operation"]["args"]["amount"] =
        json!({"kind":"Constant","args":1});
    cases.push(("different normal amount", value));
    let mut value = original.clone();
    for i in 0..2 {
        value["args"]["unpaid"]["args"]["body"]["instructions"][i]["args"]["operation"]["args"]["amount"]
            ["args"]["args"]["filter"]["args"][0]["args"] = json!("Land");
    }
    cases.push(("different counted type", value));
    let mut value = original.clone();
    value["args"]["paid"]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]["source"] =
        json!({"kind":"Target", "args":{"slot":0,"index":0}});
    cases.push(("different damage source", value));
    let mut value = original.clone();
    for i in 0..2 {
        value["args"]["unpaid"]["args"]["body"]["instructions"][i]["args"]["operation"]["args"]["amount"]
            ["args"]["args"]["filter"]["args"][1]["args"]["args"] = json!({"kind":"EventSubject"});
    }
    cases.push(("different counted controller", value));
    let mut value = original.clone();
    value["args"]["paid"]["args"]["body"]["instructions"][1]["args"]["operation"]["kind"] =
        json!("LoseLife");
    cases.push(("different paid effect", value));
    let mut value = original.clone();
    value["args"]["cost"]["parts"]
        .as_array_mut()
        .unwrap()
        .push(json!({"Mana":[{"Generic":1}]}));
    cases.push(("additional cost", value));
    for (name, invalid) in cases {
        assert!(lower(invalid).is_err(), "accepted {name}");
    }
}

#[test]
fn variable_cleave_rejects_unbound_and_extra_body_operands() {
    let mut unbound = branch();
    for index in 0..2 {
        unbound["args"]["unpaid"]["args"]["body"]["instructions"][index]["args"]["operation"]["args"]
            ["amount"] = json!({"kind":"AnnouncedX"});
    }
    assert!(lower(unbound).is_err(), "normal form cannot read unbound X");

    let mut extra = branch();
    let instruction = extra["args"]["paid"]["args"]["body"]["instructions"][1].clone();
    extra["args"]["paid"]["args"]["body"]["instructions"]
        .as_array_mut()
        .unwrap()
        .push(instruction);
    assert!(
        lower(extra).is_err(),
        "additional paid operation must be refused"
    );
}

#[test]
fn variable_cleave_accepts_representable_costs_with_one_x() {
    let cases = [
        (json!(["X"]), vec![crate::ManaSymbol::Variable]),
        (
            json!(["X", {"Generic":2}]),
            vec![crate::ManaSymbol::Variable, crate::ManaSymbol::Generic(2)],
        ),
        (
            json!([{"Color":"Blue"}, "X"]),
            vec![
                crate::ManaSymbol::Kind(crate::ManaKind::Blue),
                crate::ManaSymbol::Variable,
            ],
        ),
        (
            json!(["X", {"Color":"Green"}, {"Color":"Blue"}, {"Generic":3}]),
            vec![
                crate::ManaSymbol::Variable,
                crate::ManaSymbol::Kind(crate::ManaKind::Green),
                crate::ManaSymbol::Kind(crate::ManaKind::Blue),
                crate::ManaSymbol::Generic(3),
            ],
        ),
    ];
    for (symbols, expected) in cases {
        let mut value = branch();
        value["args"]["cost"]["parts"][0]["ManaWithX"]["mana"] = symbols;
        let NodeAbility::Group(group) = lower(value).expect("representable variable cost") else {
            panic!("casting form group");
        };
        let NodeAbility::Spell(body) = &group.parts[0].ability else {
            panic!("casting form spell");
        };
        let forms = body.modes.as_ref().expect("two forms");
        let Some(CastingForm::Cleave(cost)) = &forms.casting_form else {
            panic!("cleave cost");
        };
        assert_eq!(cost.symbols, expected);
        let [normal, paid] = forms.modes.as_slice() else {
            panic!("two casting forms");
        };
        assert!(
            !normal
                .program
                .parameters
                .iter()
                .any(|p| p.value_type == vizier_rules::ValueType::Int)
        );
        let integers: Vec<_> = paid
            .program
            .parameters
            .iter()
            .filter(|p| p.value_type == vizier_rules::ValueType::Int)
            .copied()
            .collect();
        assert_eq!(integers.len(), 1);
        assert_eq!(amount_inputs(&paid.program), (integers[0], integers[0]));
    }
}

#[test]
fn variable_cleave_rejects_a_zero_fixed_component() {
    let mut value = branch();
    value["args"]["cost"]["parts"][0]["ManaWithX"]["mana"] = json!(["X", {"Generic":0}]);
    assert!(lower(value).is_err());
}

#[test]
fn flare_variable_cleave_refuses_a_printed_x_binding() {
    let ability: ir::Ability = serde_json::from_value(branch()).unwrap();
    let mut lowering = Lowering::default();
    lowering.spell_x = true;
    assert!(frame::lower_ability(&mut lowering, &ability).is_err());
}
