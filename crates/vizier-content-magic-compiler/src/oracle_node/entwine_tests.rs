//! Entwine preserves modes and adds only the paid all-modes choice.
use super::CompilePath;
use vizier_rules::{ActionKind, Capability, Operation, ProposalKind};

fn source(name: &str, mana: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f401", "name":name,
        "layout":"normal", "mana_cost":mana, "type_line":"Instant",
        "oracle_text":text, "keywords":["Entwine"]
    }))
    .unwrap()
}

#[test]
fn entwine_counter_group_then_proliferate_has_independent_modes() {
    let text = "Choose one —\n• Put a +1/+1 counter on each of up to two target creatures.\n• Proliferate.\nEntwine {3}{W}";
    let mut card = source("Unbounded Potential", "{1}{W}", text);
    card.keywords.push("Proliferate".into());
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, CompilePath::Node, "{:?}", compiler.audit_nodes(&card));
    let card = result.unwrap();
    let ability = &card.abilities[0];
    let choice = ability.spec.mode_choice.as_ref().unwrap();
    assert_eq!((choice.minimum, choice.maximum), (1, 2));
    let cost = choice.extension.entwine.as_ref().unwrap();
    assert_eq!(
        cost.mana_cost.symbols,
        [
            crate::ManaSymbol::Generic(3),
            crate::ManaSymbol::Kind(crate::ManaKind::White)
        ]
    );
    assert!(cost.additional_costs.is_empty());
    assert_eq!(ability.modes.len(), 2);
    let first = &ability.modes[0];
    assert_eq!(first.targets.len(), 1);
    assert_eq!((first.targets[0].minimum, first.targets[0].maximum), (0, 2));
    assert_eq!(
        first.targets[0].predicate,
        crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
    );
    assert!(
        first
            .program
            .required_capabilities
            .contains(&Capability::CounterChangeProposal)
    );
    let batch = first
        .program
        .operations
        .iter()
        .find_map(|op| {
            if let Operation::Simultaneous {
                maximum: 2,
                operations,
            } = op
            {
                Some(operations)
            } else {
                None
            }
        })
        .unwrap();
    let [
        Operation::ForEach {
            maximum: 2,
            operations,
            ..
        },
    ] = batch.as_slice()
    else {
        panic!("expected bounded target batch")
    };
    let inputs = operations
        .iter()
        .find_map(|op| {
            if let Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            } = op
            {
                Some(inputs)
            } else {
                None
            }
        })
        .unwrap();
    let [_, counter, amount] = inputs.as_slice() else {
        panic!("counter operands")
    };
    assert!(first.program.operations.iter().any(|op| matches!(op, Operation::ConstInt { out, value } if out == counter && *value == crate::CounterKind::PlusOnePlusOne.runtime_tag())));
    assert!(
        first
            .program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ConstInt { out, value: 1 } if out == amount))
    );
    let second = &ability.modes[1];
    assert!(second.targets.is_empty());
    assert!(second.program.operations.iter().any(|op| matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::Proliferate,
            ..
        }
    )));
    let programs = [first.program.clone(), second.program.clone()];
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let modes = &catalog.abilities[0].mode_choice.as_ref().unwrap().modes;
    assert_eq!(catalog.program(modes[0].program).unwrap(), &programs[0]);
    assert_eq!(catalog.program(modes[1].program).unwrap(), &programs[1]);
}

#[test]
fn modal_counter_and_proliferate_refuse_unbound_operands() {
    use super::{bindings::Scope, context::Lowering, operation::lower_operation};
    use oracle_ir_grammar::model::ir;

    let counters: ir::Operation = serde_json::from_value(serde_json::json!({
        "kind":"PutCounters", "args":{"placements":[{
            "amount":{"kind":"Constant","args":1}, "kind":{"PowerToughness":[1,1]},
            "recipients":{"kind":"Objects","args":{"kind":"Targets","args":0}}, "selection":null
        }]}
    }))
    .unwrap();
    assert!(lower_operation(&mut Lowering::default(), &mut Scope::default(), &counters).is_err());
    let proliferate = ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        action: ir::KeywordAction::Proliferate {
            times: Some(ir::Expr::Constant(-1)),
        },
    };
    assert!(
        lower_operation(
            &mut Lowering::default(),
            &mut Scope::default(),
            &proliferate
        )
        .is_err()
    );
}

#[test]
fn entwine_preserves_modes_costs_and_rendering() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (name, mana, text) in [
        (
            "Rain of Rust",
            "{3}{R}{R}",
            "Choose one —\n• Destroy target artifact.\n• Destroy target land.\nEntwine {3}{R}",
        ),
        (
            "Dream's Grip",
            "{U}",
            "Choose one —\n• Tap target permanent.\n• Untap target permanent.\nEntwine {1}",
        ),
        (
            "Betrayal of Flesh",
            "{5}{B}",
            "Choose one —\n• Destroy target creature.\n• Return target creature card from your graveyard to the battlefield.\nEntwine—Sacrifice three lands.",
        ),
    ] {
        let card = source(name, mana, text);
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, CompilePath::Node, "{name}: {node:?}");
        let node = node.unwrap();
        assert_eq!(node.abilities.len(), 1);
        let choice = node.abilities[0].spec.mode_choice.as_ref().unwrap();
        assert_eq!((choice.minimum, choice.maximum), (1, 2));
        assert!(choice.extension.entwine.is_some());
        assert_eq!(node.abilities[0].modes.len(), 2);
        assert!(
            node.abilities[0]
                .modes
                .iter()
                .all(|mode| mode.targets.len() == 1)
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{name}: {:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}

#[test]
fn entwine_refuses_inconsistent_paid_modes() {
    use oracle_ir_grammar::model::ir;
    let modes = serde_json::json!({
        "budget":null, "count":{"minimum":{"kind":"Constant","args":1},"maximum":{"kind":"Constant","args":1}},
        "mechanism":{"Announced":{"chooser":"Controller","method":"PlayerChoice"}},
        "options":[
            {"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"Draw","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":1}}},"result":u32::MAX}}]},"requires":null,"weight":1},
            {"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"kind":"Effect","args":{"operation":{"kind":"GainLife","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"amount":{"kind":"Constant","args":2}}},"result":u32::MAX-1}}]},"requires":null,"weight":1}
        ],
        "rules":{"acceptance":"Required","availability":"Any","repetition":"OnceEach","surcharge":null,"targets":"MayShare"}
    });
    let spell = serde_json::json!({"kind":"Spell","args":{"announcement":{"modes":modes,"targets":[]},"body":{"instructions":[]}}});
    let mut paid = spell.clone();
    paid["args"]["announcement"]["modes"]["count"]["minimum"]["args"] = 2.into();
    paid["args"]["announcement"]["modes"]["count"]["maximum"]["args"] = 2.into();
    let branch = serde_json::json!({"kind":"CostBranch","args":{"keyword":"Entwine","cost":{"parts":[{"Mana":[{"Generic":2}]}]},"unpaid":spell,"paid":paid}});
    let lower = |value| {
        let ability: ir::Ability = serde_json::from_value(value).unwrap();
        super::frame::lower_ability(&mut super::context::Lowering::default(), &ability)
    };
    assert!(lower(branch.clone()).is_ok());
    for path in ["count", "option", "target"] {
        let mut invalid = branch.clone();
        if path == "count" {
            invalid["args"]["paid"]["args"]["announcement"]["modes"]["count"]["maximum"]["args"] =
                1.into();
        } else if path == "option" {
            invalid["args"]["paid"]["args"]["announcement"]["modes"]["options"][1]["body"]["instructions"]
                [0]["args"]["operation"]["args"]["amount"]["args"] = 3.into();
        } else {
            invalid["args"]["paid"]["args"]["announcement"]["modes"]["options"][1]["announcement"]
                ["targets"] = serde_json::json!([{
                "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
                "distribute":null,"filter":{"kind":"Any"},"kind":"Player","players":{"kind":"All"},"slot":0
            }]);
        }
        assert!(lower(invalid).is_err());
    }
}
