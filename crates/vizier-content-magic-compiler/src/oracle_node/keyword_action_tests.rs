//! Learn's controller, decision ownership, and composition boundary.

use oracle_ir_grammar::model::ir;
use vizier_rules::{ActionKind, Capability, ProgramKind};

use super::super::bindings::{Extent, Resolution, Scope};
use super::super::context::Lowering;

#[test]
fn convert_then_adapt_uses_source_and_checks_the_previous_action() {
    use super::super::bindings::Bindings;
    use oracle_ir_grammar::model::ir::{
        Expr, KeywordAction, ObjectRef, Operation, PlayerRef, PlayerSet,
    };
    let actor = PlayerSet::One(PlayerRef::AbilityController);
    let convert = KeywordAction::Convert {
        object: ObjectRef::Source,
    };
    let adapt = KeywordAction::Adapt {
        subject: None,
        amount: Expr::Constant(3),
    };
    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: Bindings::with_source(),
        whole_step: true,
        final_step: true,
        ..Scope::default()
    };
    for action in [&convert, &adapt] {
        let operation = Operation::Keyword {
            actor: actor.clone(),
            action: action.clone(),
        };
        super::lower_keyword(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            &actor,
            action,
        )
        .unwrap();
    }
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert_eq!(
        vizier_content_magic::convert_adapt_program::decode(&program),
        Some(3)
    );

    let mut scope = Scope {
        resolution: Resolution::Activated,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let operation = Operation::Keyword {
        actor: actor.clone(),
        action: adapt.clone(),
    };
    assert!(
        super::lower_keyword(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            &actor,
            &adapt
        )
        .is_err()
    );
}

#[test]
fn triggered_prepare_binds_source_and_rejects_unbound_source() {
    use super::super::bindings::Bindings;
    use vizier_rules::Operation;
    let actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let action = ir::KeywordAction::Prepare {
        object: ir::ObjectRef::Source,
    };
    let operation = ir::Operation::Keyword {
        actor: actor.clone(),
        action: action.clone(),
    };
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    super::lower_keyword(
        &mut Lowering::default(),
        &mut scope,
        &operation,
        &actor,
        &action,
    )
    .unwrap();
    let program = scope.emitter.finish(ProgramKind::TriggerResolution);
    assert!(program.operations.iter().any(|op| matches!(op, Operation::ApplyAction {kind: ActionKind::PrepareObject, inputs, ..} if inputs.len() == 1)));
    let mut missing = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    assert!(
        super::lower_keyword(
            &mut Lowering::default(),
            &mut missing,
            &operation,
            &actor,
            &action
        )
        .is_err()
    );
    let mut source = Scope {
        resolution: Resolution::Triggered,
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        super::lower_keyword(
            &mut Lowering::default(),
            &mut source,
            &operation,
            &ir::PlayerSet::All,
            &action,
        )
        .is_err()
    );
}

#[test]
fn prepare_face_trigger_normal_path_keeps_face_and_catalog() {
    use super::super::CompilePath;
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000ae04",
        "name":"Encouraging Aviator // Jump", "layout":"prepare", "keywords":["Flying", "Prepared"],
        "card_faces":[
            {"name":"Encouraging Aviator", "mana_cost":"{1}{W}", "type_line":"Creature — Human Pilot", "power":"2", "toughness":"2", "oracle_text":"Flying\nWhenever this creature attacks, it becomes prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)"},
            {"name":"Jump", "mana_cost":"{U}", "type_line":"Instant", "oracle_text":"Target creature gains flying until end of turn."}
        ]
    })).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    assert!(card.abilities.iter().any(|ability| ability.face_index == 0
        && ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: ActionKind::PrepareObject,
                ..
            }
        ))));
    assert!(card.abilities.iter().any(|ability| ability.face_index == 1));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    assert_eq!(catalog.cards[0].faces.len(), 2);
}

fn source(name: &str, text: &str, type_line: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ae03",
        "name": name,
        "layout": "normal",
        "type_line": type_line,
        "oracle_text": text,
        "keywords": ["Learn"]
    }))
    .unwrap()
}

#[test]
fn learn_standalone_normal_path_keeps_canonical_decisions() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let card = source("Learning Probe", "Learn.", "Sorcery");
    let (path, result) = compiler.compile_with_path(&card, &rules);
    assert_eq!(path, super::super::CompilePath::Node);
    let result = result.unwrap();
    let ability = &result.abilities[0];
    assert_eq!(
        ability.program,
        vizier_content_magic::learn_program(ProgramKind::Resolution).unwrap()
    );
    assert!(
        ability
            .program
            .required_capabilities
            .contains(&Capability::PlayerDecision)
    );
    assert!(ability.display.is_some());
}

#[test]
fn learn_refuses_unsupported_actor_and_decision_contexts() {
    let actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let action = ir::KeywordAction::Learn;
    let operation = ir::Operation::Keyword {
        actor: actor.clone(),
        action: action.clone(),
    };
    for (resolution, extent, optional, acting) in [
        (Resolution::Spell, Extent::Whole, false, ir::PlayerSet::All),
        (Resolution::Activated, Extent::Whole, false, actor.clone()),
        (Resolution::Spell, Extent::Branch, false, actor.clone()),
        (Resolution::Spell, Extent::Whole, true, actor.clone()),
        (Resolution::Spell, Extent::Step, false, actor.clone()),
    ] {
        let mut scope = Scope {
            resolution,
            extent,
            optional_resolution: optional,
            ..Scope::default()
        };
        assert!(
            super::lower_keyword(
                &mut Lowering::default(),
                &mut scope,
                &operation,
                &acting,
                &action,
            )
            .is_err()
        );
    }
}

#[test]
fn learn_composed_normal_path_keeps_prior_effect_and_metadata() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (name, text, kind) in [
        (
            "Arcane Subtraction",
            "Target creature gets -4/-0 until end of turn.\nLearn.",
            "Instant",
        ),
        ("Cram Session", "You gain 4 life.\nLearn.", "Sorcery"),
        (
            "Enthusiastic Study",
            "Target creature gets +3/+1 and gains trample until end of turn.\nLearn.",
            "Instant",
        ),
        (
            "Guiding Voice",
            "Put a +1/+1 counter on target creature.\nLearn.",
            "Sorcery",
        ),
        (
            "Igneous Inspiration",
            "Igneous Inspiration deals 3 damage to any target.\nLearn.",
            "Sorcery",
        ),
        ("Pop Quiz", "Draw a card.\nLearn.", "Instant"),
        (
            "Study Break",
            "Tap up to two target creatures.\nLearn.",
            "Instant",
        ),
    ] {
        let card = source(name, text, kind);
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(path, super::super::CompilePath::Node, "{name}");
        let result = result.unwrap();
        let ability = &result.abilities[0];
        assert!(ability.display.is_some(), "{name}");
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&Capability::PlayerDecision),
            "{name}"
        );
        assert!(
            vizier_content_magic::decode_learn_suffix(&ability.program).is_some(),
            "{name}"
        );
    }
}

#[test]
fn source_entry_unattaches_host_and_keeps_control_selector() {
    use super::super::CompilePath;
    use vizier_rules::Operation;
    let source = super::super::tests::probe_source(
        "Enchantment — Aura",
        "Enchant Equipment\nWhen this Aura enters, unattach enchanted Equipment.\nYou control enchanted Equipment.",
    );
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
    assert_eq!(
        card.abilities[2]
            .static_selector
            .as_ref()
            .unwrap()
            .object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    assert_eq!(
        crate::decode_static_operation(&card.abilities[2].program),
        Ok(crate::StaticOperation::SetControllerToSourceController)
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let program = catalog
        .program(catalog.abilities[1].programs.resolution.unwrap())
        .unwrap();
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ApplyAction { kind: ActionKind::DetachAttachedObject, inputs, .. } if inputs.is_empty())));
}

#[test]
fn unattach_rejects_other_source_and_nonentry() {
    let actor = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let action = ir::KeywordAction::Unattach {
        object: ir::ObjectRef::AttachedToCurrentOrLastKnown(Box::new(ir::ObjectRef::Source)),
    };
    let operation = ir::Operation::Keyword {
        actor: actor.clone(),
        action: action.clone(),
    };
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        final_step: true,
        ..Scope::default()
    };
    assert!(
        super::lower_keyword(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            &actor,
            &action
        )
        .is_err()
    );
    scope.source_entry = true;
    let wrong = ir::KeywordAction::Unattach {
        object: ir::ObjectRef::Source,
    };
    assert!(
        super::lower_keyword(
            &mut Lowering::default(),
            &mut scope,
            &operation,
            &actor,
            &wrong
        )
        .is_err()
    );
}
