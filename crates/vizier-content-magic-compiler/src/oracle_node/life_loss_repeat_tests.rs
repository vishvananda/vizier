use super::super::{CompilePath, context::Lowering, frame};
use oracle_ir_grammar::model::ir;
use vizier_rules::Operation;

fn ability_json() -> serde_json::Value {
    serde_json::from_str(r#"{"kind":"Triggered","args":{
        "announcement":{"modes":null,"targets":[]},
        "event":{"Player":{"event":"LosesLife","objects":null,"players":{"kind":"One","args":{"kind":"AbilityController"}}}},
        "intervening_if":null,"limits":{"per_turn":null,"total":null},
        "body":{"instructions":[{"kind":"RepeatableWithLimit","args":{
            "amount":{"kind":"EventAmount"},"body":{"instructions":[
                {"kind":"Effect","args":{"result":0,"operation":{"kind":"PayCost","args":{"player":{"kind":"AbilityController"},"optional":true,"cost":{"parts":[{"Discard":{"count":{"kind":"Constant","args":1},"filter":{"kind":"Any"},"random":false}}]}}}}},
                {"kind":"If","args":{"condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":0}},"otherwise":{"instructions":[]},"then":{"instructions":[
                    {"kind":"Effect","args":{"result":4294967295,"operation":{"kind":"Sacrifice","args":{"players":{"kind":"One","args":{"kind":"AbilityController"}},"objects":{"kind":"Zone","args":{"kind":"Permanent","scope":{"Shared":"Battlefield"},"filter":{"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Source"}}}}},"choose":{"AsManyAsCan":{"kind":"Constant","args":1}}}}}}
                ]}}},
                {"kind":"Effect","args":{"result":4294967294,"operation":{"kind":"RepeatProcess"}}}
            ]}
        }}]}
    }}"#).unwrap()
}

#[test]
fn life_loss_repeat_payment_requires_independent_operands() {
    let valid = ability_json();
    let ability: ir::Ability = serde_json::from_value(valid.clone()).unwrap();
    assert!(frame::lower_ability(&mut Lowering::default(), &ability).is_ok());
    for (pointer, value) in [
        ("/args/event/Player/event", serde_json::json!("GainsLife")),
        (
            "/args/event/Player/players/args/kind",
            serde_json::json!("EventSubject"),
        ),
        (
            "/args/body/instructions/0/args/amount",
            serde_json::json!({"kind":"Constant","args":1}),
        ),
        (
            "/args/body/instructions/0/args/body/instructions/0/args/operation/args/cost/parts/0/Discard/random",
            serde_json::json!(true),
        ),
        (
            "/args/body/instructions/0/args/body/instructions/1/args/condition/args/args",
            serde_json::json!(1),
        ),
        (
            "/args/body/instructions/0/args/body/instructions/1/args/then/instructions/0/args/operation/args/objects/args/filter",
            serde_json::json!({"kind":"Any"}),
        ),
        (
            "/args/body/instructions/0/args/body/instructions/2",
            serde_json::json!({"kind":"Group","args":{"instructions":[]}}),
        ),
    ] {
        let mut changed = valid.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        let changed: ir::Ability = serde_json::from_value(changed).unwrap();
        assert_eq!(
            frame::lower_ability(&mut Lowering::default(), &changed).is_ok(),
            pointer == "/args/body/instructions/0/args/amount",
            "{pointer}"
        );
    }
}

#[test]
fn oath_of_lim_dul_node_program_and_catalog() {
    let source: crate::CardSource = serde_json::from_str(r#"{"oracle_id":"64e163c2-2378-4e4c-aefe-5e0d2fd19988","name":"Oath of Lim-Dûl","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"Whenever you lose life, for each 1 life you lost, sacrifice a permanent other than this enchantment unless you discard a card. (Damage dealt to you causes you to lose life.)\n{B}{B}: Draw a card."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::LifeChange);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    let payment = trigger.resolution_payment.as_ref().unwrap();
    assert!(matches!(
        payment.cost,
        crate::ResolutionPaymentCostSpec::DiscardCards { count: 1 }
    ));
    assert_eq!(payment.effect_on, crate::ResolutionPaymentOutcome::Declined);
    assert_eq!(
        payment.repetition,
        crate::ResolutionPaymentRepetition::ForEachLifeLost
    );
    let sacrifice = trigger.resolution_sacrifice.as_ref().unwrap();
    assert!(sacrifice.exclude_source);
    assert_eq!(sacrifice.minimum, 1);
    assert!(
        matches!(&sacrifice.predicate, crate::TargetSpecPredicate::PermanentTypes(kinds) if kinds == &crate::PermanentType::ALL)
    );
    assert!(matches!(
        ability.program.operations.as_slice(),
        [Operation::Return]
    ));
    assert!(card.abilities.iter().any(|ability| {
        ability.spec.activation.is_some()
            && ability.program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: vizier_rules::ProposalKind::Draw,
                        ..
                    }
                )
            })
    }));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let catalog_ability = catalog
        .abilities
        .iter()
        .find(|a| a.trigger.is_some())
        .unwrap();
    let trigger = catalog_ability.trigger.as_ref().unwrap();
    assert_eq!(trigger.captures, vec![crate::TriggerCapture::LifeLost]);
    let resolution = catalog
        .program(catalog_ability.programs.resolution.unwrap())
        .unwrap();
    assert!(matches!(
        resolution.operations.as_slice(),
        [Operation::Return]
    ));
}

#[test]
fn controller_life_amount_has_one_directional_integer_capture() {
    use crate::TriggerCapture::{LifeGained, LifeLost};
    for (text, expected) in [
        (
            "Whenever you gain life, put that many +1/+1 counters on this creature.",
            Some(LifeGained),
        ),
        (
            "Whenever you lose life, draw that many cards.",
            Some(LifeLost),
        ),
        (
            "Whenever you gain life, put a +1/+1 counter on this creature.",
            None,
        ),
    ] {
        let row = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000aa49",
            "name":"Life Observer", "layout":"normal", "mana_cost":"{G}",
            "type_line":"Creature — Elemental", "power":"2","toughness":"2",
            "oracle_text":text,
        })
        .to_string();
        let card = crate::compile_oracle_fixture(&row, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&row, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let ability = &loaded.catalog.abilities[0];
        assert_eq!(
            ability.trigger.as_ref().unwrap().captures,
            expected.as_slice()
        );
        let program = loaded
            .catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(
            program
                .parameters
                .iter()
                .filter(|p| p.value_type == vizier_rules::ValueType::Int)
                .count(),
            usize::from(expected.is_some())
        );
        for wrong in [
            vec![LifeGained],
            vec![LifeLost],
            vec![LifeGained, LifeGained],
        ] {
            if wrong == expected.as_slice() {
                continue;
            }
            let mut catalog = loaded.catalog.clone();
            catalog.abilities[0].trigger.as_mut().unwrap().captures = wrong;
            assert!(
                vizier_content_magic::validate_catalog(&catalog, &loaded.ruleset).is_err(),
                "{text}"
            );
        }
    }
}
