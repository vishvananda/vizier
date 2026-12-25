//! Typed action selection and operand refusal.

use super::super::bindings::{Bindings, Extent, Resolution, Scope};
use super::super::context::Lowering;
use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, ProgramKind};

fn operation(value: serde_json::Value) -> ir::Operation {
    serde_json::from_value(value).expect("typed operation")
}

fn keyword(action: &str, zone: &str) -> ir::Operation {
    operation(serde_json::json!({"kind":"KeywordEach","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "objects":{"kind":"Zone","args":{"scope":{"Shared":zone},"kind":"Permanent","filter":{"kind":"CardType","args":"Creature"}}},
        "action":action
    }}))
}

fn lower_keyword(op: &ir::Operation, scope: &mut Scope) -> bool {
    if let ir::Operation::KeywordEach {
        actor,
        objects,
        action,
    } = op
    {
        super::lower_keyword_each(&mut Lowering::default(), scope, op, actor, objects, action)
            .is_ok()
    } else {
        false
    }
}

#[test]
fn change_of_plans_lowers_sequential_connive_and_subset() {
    use super::super::CompilePath;
    use vizier_rules::{IterationAuthority, Operation, QueryKind, SelectorKind};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"b2f43df5-ec64-4375-b67f-b198732ab0b1", "name":"Change of Plans",
        "layout":"normal", "mana_cost":"{X}{1}{U}", "type_line":"Instant",
        "keywords":["Connive"],
        "oracle_text":"Each of X target creatures you control connive. You may have any number of them phase out. (To have a creature connive, draw a card, then discard a card. If you discarded a nonland card, put a +1/+1 counter on that creature. Treat phased-out permanents and anything attached to them as though they don't exist until their controller's next turn.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        ability.spec.targets[0].count_binding,
        crate::TargetCountBinding::ExactlyChosenX
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::Select { selector: SelectorKind::LegalTargets, out: targets, .. },
        Operation::ConstInt { value: 1, .. },
        Operation::ForEach { collection, authority: IterationAuthority::FiniteCollection, operations, .. },
        Operation::ApplyAction { kind: ActionKind::SubsetPhaseOut, inputs, continuation_slot: Some(1), .. },
        Operation::Return,
    ] if targets == collection && inputs.as_slice() == [*targets] && matches!(operations.as_slice(), [
        Operation::Query { kind: QueryKind::TargetController, .. },
        Operation::ApplyAction { kind: ActionKind::Connive, continuation_slot: Some(0), .. },
    ])));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn connive_group_requires_a_typed_controlled_creature_binding() {
    let op = operation(serde_json::json!({"kind":"KeywordEach","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "objects":{"kind":"Targets","args":0}, "action":"Connive"
    }}));
    assert!(!lower_keyword(&op, &mut Scope::default()));
}

#[test]
fn keyword_each_battlefield_selection_and_refusals() {
    for (action, kind) in [
        ("Suspect", ActionKind::SuspectObject),
        ("Unsuspect", ActionKind::RemoveSuspectedObject),
    ] {
        let op = keyword(action, "Battlefield");
        let mut scope = Scope::default();
        assert!(lower_keyword(&op, &mut scope));
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CoreAction(kind))
        );
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CandidateSelection)
        );
        let bad_zone = keyword(action, "Graveyard");
        assert!(!lower_keyword(&bad_zone, &mut Scope::default()));
        let mut wrong_actor = op.clone();
        if let ir::Operation::KeywordEach { actor, .. } = &mut wrong_actor {
            *actor = ir::PlayerSet::All;
        }
        assert!(!lower_keyword(&wrong_actor, &mut Scope::default()));
    }
}

#[test]
fn battlefield_arrival_can_be_suspected_by_its_result() {
    let source = super::super::tests::probe_source(
        "Sorcery",
        "Return target creature card from your graveyard to the battlefield. Suspect it.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        super::super::CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = card.unwrap();
    let program = &card.abilities[0].program;
    assert!(program.operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ApplyAction { kind: ActionKind::ReanimateSuspectedObject, inputs, .. }
        if inputs.len() == 3)));
    assert_eq!(card.abilities[0].spec.targets.len(), 1);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let unbound = operation(serde_json::json!({"kind":"KeywordEach","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "objects":{"kind":"One","args":{"kind":"Result","args":{"result":0,"index":0,"phase":"After"}}},
        "action":"Suspect"
    }}));
    assert!(!lower_keyword(&unbound, &mut Scope::default()));
}

#[test]
fn source_suspect_attack_compiles_with_intervening_condition() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"4ae7f959-9f44-4769-8bd3-49ca18928aba", "name":"Rubblebelt Braggart",
        "layout":"normal", "mana_cost":"{4}{R}", "type_line":"Creature — Lizard Warrior",
        "power":"5", "toughness":"5", "keywords":[],
        "oracle_text":"Whenever this creature attacks, if it's not suspected, you may suspect it. (A suspected creature has menace and can't block.)"
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(trigger.intervening_condition.is_some());
    assert!(ability.trigger_optional);
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::ApplyAction {
            kind: ActionKind::SuspectObject,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_suspect_requires_a_bound_source_and_controller_actor() {
    let op = operation(serde_json::json!({"kind":"KeywordEach","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "objects":{"kind":"One","args":{"kind":"Source"}}, "action":"Suspect"
    }}));
    assert!(!lower_keyword(&op, &mut Scope::default()));
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(lower_keyword(&op, &mut scope));
    let mut wrong = op.clone();
    if let ir::Operation::KeywordEach { actor, .. } = &mut wrong {
        *actor = ir::PlayerSet::All;
    }
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(!lower_keyword(&wrong, &mut scope));
}

#[test]
fn keyword_each_goad_normal_path() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"9b084cd4-cc21-4f3a-9ac5-1e1160a31aa6", "name":"Disrupt Decorum",
        "layout":"normal", "mana_cost":"{2}{R}{R}", "type_line":"Sorcery",
        "oracle_text":"Goad all creatures you don't control. (Until your next turn, those creatures attack each combat if able and attack a player other than you if able.)",
        "keywords":["Goad"]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &crate::default_ruleset().unwrap());
    assert_eq!(path, super::super::CompilePath::Node);
    let result = result.unwrap();
    let ability = &result.abilities[0];
    assert!(ability.display.is_some());
    assert!(
        ability
            .program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::CreateRuleEffect))
    );
}

#[test]
fn cipher_node_preserves_spell_and_links_trigger() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for (name, id, body, mana) in [
        (
            "Last Thoughts",
            "649d983a-e861-4893-8ae8-fb0a22cfad0a",
            "Draw a card.",
            "{3}{U}",
        ),
        (
            "Mental Vapors",
            "e0151f37-790b-47f4-9928-cd8f32f68e4c",
            "Target player discards a card.",
            "{3}{B}",
        ),
        (
            "Paranoid Delusions",
            "129cec2c-fc1b-4ce6-98f2-2123e4dbd1ae",
            "Target player mills three cards.",
            "{U}{B}",
        ),
        (
            "Midnight Recovery",
            "7904025c-7120-4362-abe9-a9f5fb64447f",
            "Return target creature card from your graveyard to your hand.",
            "{3}{B}",
        ),
        (
            "Call of the Nightwing",
            "919d21ad-3d1e-4f80-8005-64e3f8bf64d1",
            "Create a 1/1 blue and black Horror creature token with flying.",
            "{2}{U}{B}",
        ),
    ] {
        let make = |text: String, keywords: Vec<&str>| -> crate::CardSource {
            serde_json::from_value(serde_json::json!({
                "oracle_id": id, "name": name, "layout": "normal", "mana_cost": mana,
                "type_line": "Sorcery", "oracle_text": text, "keywords": keywords
            }))
            .unwrap()
        };
        let plain = make(body.to_owned(), vec![]);
        let source = make(format!("{body}\nCipher"), vec!["Cipher"]);
        let (_, plain) = compiler.compile_with_path(&plain, &ruleset);
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::super::CompilePath::Node, "{name}");
        let result = result.unwrap();
        let plain = plain.unwrap();
        assert_eq!(result.abilities.len(), 2, "{name}");
        let prefix = vizier_content_magic::cipher_program::decode_encoding_prefix(
            &result.abilities[0].program,
        )
        .unwrap();
        assert_eq!(
            prefix.operations, plain.abilities[0].program.operations,
            "{name}"
        );
        assert_eq!(
            prefix.parameters, plain.abilities[0].program.parameters,
            "{name}"
        );
        assert_eq!(
            result.abilities[0].spec.targets, plain.abilities[0].spec.targets,
            "{name}"
        );
        assert_eq!(
            result.abilities[0].tokens, plain.abilities[0].tokens,
            "{name}"
        );
        assert!(vizier_content_magic::cipher_program::is_cast_copy(
            &result.abilities[1].program
        ));
        assert!(!result.abilities[1].intrinsic);
        assert!(result.card.keywords.is_empty());
    }
}

#[test]
fn cipher_refuses_wrong_operands_and_frame() {
    let value = serde_json::json!({"kind":"KeywordEach","args":{
        "actor":{"kind":"One","args":{"kind":"AbilityController"}},
        "objects":{"kind":"One","args":{"kind":"Source"}}, "action":"Cipher"
    }});
    let make_scope = || Scope {
        resolution: Resolution::Spell,
        final_step: true,
        ..Scope::default()
    };
    assert!(lower_keyword(&operation(value.clone()), &mut make_scope()));
    let mut bad_actor = value.clone();
    bad_actor["args"]["actor"] = serde_json::json!({"kind":"All"});
    let mut bad_object = value.clone();
    bad_object["args"]["objects"] =
        serde_json::json!({"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}});
    for bad in [bad_actor, bad_object] {
        assert!(!lower_keyword(&operation(bad), &mut make_scope()));
    }
    let mut nonfinal = make_scope();
    nonfinal.final_step = false;
    assert!(!lower_keyword(&operation(value.clone()), &mut nonfinal));
    let mut triggered = make_scope();
    triggered.resolution = Resolution::Triggered;
    assert!(!lower_keyword(&operation(value), &mut triggered));
}

fn duplicate() -> ir::Operation {
    operation(serde_json::json!({"kind":"DuplicateCounters","args":{
        "from":{"On":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Source"}}}},
        "to":{"kind":"Objects","args":{"kind":"One","args":{"kind":"Target","args":{"slot":0,"index":0}}}},
        "copies":"All","kind":null
    }}))
}

#[test]
fn duplicate_departed_counters_requires_predecessor_and_permanent() {
    use vizier_rules::ValueType;
    let op = duplicate();
    let make_scope = |departed: bool, permanent: bool| {
        let mut scope = Scope {
            resolution: Resolution::Triggered,
            extent: Extent::Whole,
            bindings: if departed {
                Bindings::with_departed_source()
            } else {
                Bindings::with_source()
            },
            ..Scope::default()
        };
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, target, permanent);
        scope
    };
    let mut good = make_scope(true, true);
    assert!(super::lower_duplicate_counters(&mut Lowering::default(), &mut good, &op).is_ok());
    assert!(
        good.emitter
            .finish(ProgramKind::TriggerResolution)
            .required_capabilities
            .contains(&Capability::CoreAction(
                ActionKind::DuplicateDepartedCounters
            ))
    );
    // A source that has not left gives the counters that it has.
    assert!(
        super::lower_duplicate_counters(
            &mut Lowering::default(),
            &mut make_scope(false, true),
            &op
        )
        .is_ok()
    );
    assert!(
        super::lower_duplicate_counters(
            &mut Lowering::default(),
            &mut make_scope(true, false),
            &op
        )
        .is_err()
    );
}

#[test]
fn optional_departed_counter_copy_visits_only_the_legal_target() {
    use crate::oracle_node::CompilePath;
    let mut source = crate::oracle_node::tests::probe_source(
        "Creature — Human",
        "When this creature dies, if it had counters on it, put those counters on up to one target creature.",
    );
    source.power = Some("1".into());
    source.toughness = Some("1".into());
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
    let trigger = &card.abilities[0];
    assert_eq!(trigger.spec.targets[0].minimum, 0);
    assert_eq!(trigger.spec.targets[0].maximum, 1);
    assert!(vizier_content_magic::is_departed_counter_condition(
        trigger.condition_program.as_ref().unwrap()
    ));
    assert_eq!(
        trigger.program,
        vizier_content_magic::duplicate_departed_counters_target_group_program()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn observed_death_counter_copy_uses_the_retained_donor() {
    use crate::oracle_node::CompilePath;
    let mut source = crate::oracle_node::tests::probe_source(
        "Creature — Spirit",
        "This creature enters with two +1/+1 counters on it.\nWhenever this creature or another creature you control dies, if it had counters on it, put its counters on up to one target creature you control.",
    );
    source.power = Some("0".into());
    source.toughness = Some("0".into());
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
    let ability = &card.abilities[1];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.subject, crate::TriggerSubject::SourceOrMatching);
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ZoneChangePredecessor].as_slice())
    );
    assert!(vizier_content_magic::is_departed_counter_condition(
        ability.condition_program.as_ref().unwrap()
    ));
    assert_eq!(ability.spec.targets[0].minimum, 0);
    assert_eq!(ability.spec.targets[0].maximum, 1);
    assert_eq!(
        ability.program,
        vizier_content_magic::duplicate_departed_counters_target_group_program()
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn observed_counter_donor_requires_the_observed_departure_binding() {
    let mut op = duplicate();
    if let ir::Operation::DuplicateCounters { from, .. } = &mut op {
        *from = serde_json::from_value(serde_json::json!({"On":{"kind":"Objects","args":{"kind":"One","args":{"kind":"EventSubject"}}}})).unwrap();
    }
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        extent: Extent::Whole,
        bindings: Bindings::with_departed_source(),
        ..Scope::default()
    };
    assert!(super::lower_duplicate_counters(&mut Lowering::default(), &mut scope, &op).is_err());
}

#[test]
fn source_death_counter_guard_compiles_as_retained_object_query() {
    use crate::oracle_node::CompilePath;
    let mut source = crate::oracle_node::tests::probe_source(
        "Artifact Creature — Construct",
        "This creature enters with a +1/+1 counter on it.\nWhen this creature dies, if it had counters on it, put those counters on target creature you control.",
    );
    source.power = Some("0".into());
    source.toughness = Some("0".into());
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let trigger = &card.abilities[1];
    assert!(vizier_content_magic::is_departed_counter_condition(
        trigger.condition_program.as_ref().unwrap()
    ));
    assert!(vizier_content_magic::duplicate_departed_counters_source(&trigger.program).is_some());
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn entry_or_attack_conjure_normal_path_links_the_named_card() {
    use super::super::CompilePath;
    let trainer: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"adc18cdb-fe35-4ca3-82c1-a723b17f8c6f", "name":"Wingsteed Trainer",
        "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Creature — Human Soldier",
        "power":"2", "toughness":"2", "keywords":["Conjure"],
        "oracle_text":"When Wingsteed Trainer enters the battlefield or attacks, conjure a card named Stormfront Pegasus into your hand."
    })).unwrap();
    let pegasus: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"b35c1b30-c1dc-489f-bd79-ad6566fb9389", "name":"Stormfront Pegasus",
        "layout":"normal", "mana_cost":"{1}{W}", "type_line":"Creature — Pegasus",
        "power":"2", "toughness":"1", "keywords":["Flying"], "oracle_text":"Flying"
    }))
    .unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&trainer, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    // One observer for each event of the trigger, and each links the card.
    assert_eq!(
        card.abilities
            .iter()
            .map(|ability| ability.spec.trigger.as_ref().map(|trigger| trigger.event))
            .collect::<Vec<_>>(),
        [
            Some(crate::TriggerEventKind::ZoneChange),
            Some(crate::TriggerEventKind::AttackersDeclared)
        ]
    );
    assert_eq!(
        card.named_conjure_dependencies().collect::<Vec<_>>(),
        ["Stormfront Pegasus"; 2]
    );
    assert!(card.abilities.iter().all(|ability| {
        vizier_content_magic::named_conjure::applies(
            &ability.program.operations,
            vizier_rules::ActionKind::ConjureCards,
        )
    }));
    let other = compiler.compile(&pegasus, &rules).unwrap();
    let cards = vec![card, other];
    let linked = crate::ruleset_for_cards(&rules, &cards).unwrap();
    let catalog = crate::build_catalog(cards, &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(
        catalog
            .abilities
            .iter()
            .filter(|ability| !ability.named_conjure_definitions.is_empty())
            .count(),
        2
    );
}
