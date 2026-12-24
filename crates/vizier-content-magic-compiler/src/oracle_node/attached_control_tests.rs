//! Control of an attached host follows the Aura's controller (rule 613.1b).
use super::CompilePath;

fn source(name: &str, text: &str) -> crate::CardSource {
    serde_json::from_value(serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-00000000f8f1", "name":name,
        "layout":"normal", "mana_cost":"{1}", "type_line":"Enchantment — Aura", "oracle_text":text,
    }))
    .unwrap()
}

#[test]
fn attached_control_uses_the_existing_typed_selector_and_program() {
    for (host, text) in [
        (
            crate::PermanentType::Creature,
            "Enchant creature\nYou control enchanted creature.",
        ),
        (
            crate::PermanentType::Artifact,
            "Enchant artifact\nYou control enchanted artifact.",
        ),
        (
            crate::PermanentType::Land,
            "Enchant land\nYou control enchanted land.",
        ),
        (
            crate::PermanentType::Enchantment,
            "Enchant enchantment\nYou control enchanted enchantment.",
        ),
    ] {
        let ruleset = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let card = source("Control Probe", text);
        let (path, result) = compiler.compile_with_path(&card, &ruleset);
        assert_eq!(path, CompilePath::Node, "{text}");
        let node = result.unwrap();
        let ability = &node.abilities[1];
        assert!(ability.spec.effects.is_empty());
        let selector = ability.static_selector.as_ref().unwrap();
        assert_eq!(
            selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        );
        assert_eq!(selector.permanent_types, [host]);
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::SetControllerToSourceController)
        );
        crate::draft_evidence(std::slice::from_ref(&node)).unwrap();
        let mut altered = node.clone();
        let before = altered.abilities[1].evidence_hash();
        altered.abilities[1]
            .static_selector
            .as_mut()
            .unwrap()
            .object_relation = crate::StaticObjectRelation::Source;
        assert_ne!(before, altered.abilities[1].evidence_hash());
        assert!(crate::draft_evidence(&[altered]).is_err());
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn unrepresented_control_combinations_are_refused() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Control Probe",
        "Enchant creature\nYou control enchanted creature and it gets +1/+1.",
    );
    let (path, result) = compiler.compile_with_path(&card, &ruleset);
    assert!(result.is_err(), "{path:?}");
}

#[test]
fn unrestricted_enchant_host_uses_the_any_permanent_selector() {
    let ruleset = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let card = source(
        "Confiscate",
        "Enchant permanent\nYou control enchanted permanent.",
    );
    let (path, result) = compiler.compile_with_path(&card, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let node = result.unwrap();
    let selector = node.abilities[1].static_selector.as_ref().unwrap();
    assert_eq!(
        selector.object_relation,
        crate::StaticObjectRelation::AttachedToSource
    );
    assert_eq!(selector.permanent_types, crate::PermanentType::ALL);
    let left_selector = node.abilities[1].static_selector.clone();
    let unrestricted_targets = node.abilities[0].spec.targets.clone();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&node)).unwrap();
    let catalog = crate::build_catalog(vec![node], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let union = source(
        "Union Control",
        "Enchant artifact or creature\nYou control enchanted permanent.",
    );
    let (path, result) = compiler.compile_with_path(&union, &ruleset);
    assert_eq!(path, CompilePath::Node);
    let union = result.unwrap();
    assert_eq!(union.abilities[1].static_selector, left_selector);
    assert_ne!(union.abilities[0].spec.targets, unrestricted_targets);
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&union)).unwrap();
    let catalog = crate::build_catalog(vec![union], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn source_control_is_an_interval_on_the_resolving_controller() {
    use vizier_rules::{
        DurationCondition, DurationKind, DurationObject, DurationPlayer, Operation,
    };
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let condition = DurationKind::WhileConditions(vec![DurationCondition::ObjectControlledBy {
        object: DurationObject::Source,
        player: DurationPlayer::EffectController,
    }]);
    for text in [
        "When this creature enters, gain control of target creature for as long as you control this creature.",
        "{1}{R}{R}, {T}: Gain control of target artifact for as long as you control this creature.",
    ] {
        let source = super::tests::probe_source("Creature — Human", text);
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        assert!(
            card.abilities[0]
                .program
                .operations
                .iter()
                .any(|op| matches!(
                    op, Operation::ConstDuration { value, .. } if value == &condition
                )),
            "{text}"
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[test]
fn source_departure_deadline_also_checks_the_permanent_at_resolution() {
    use vizier_rules::{DurationKind, Operation, QueryKind};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    for text in [
        "When this creature enters, gain control of target creature for as long as this creature remains on the battlefield.",
        "{T}: Gain control of target creature for as long as this creature remains on the battlefield.",
    ] {
        let source = super::tests::probe_source("Creature — Human", text);
        let (path, result) = compiler.compile_with_path(&source, &ruleset);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let card = result.unwrap();
        let ops = &card.abilities[0].program.operations;
        let present = ops
            .iter()
            .find_map(|op| {
                if let Operation::Query {
                    kind: QueryKind::ObjectInRegion,
                    out,
                    ..
                } = op
                {
                    Some(out)
                } else {
                    None
                }
            })
            .expect("source membership query");
        assert!(ops.iter().any(|op| matches!(
            op, Operation::If { condition, then_operations, else_operations }
            if condition == present && else_operations.is_empty() && matches!(
                then_operations.as_slice(), [
                    Operation::ConstDuration { value: DurationKind::WhileSource, .. },
                    Operation::ApplyAction { kind: vizier_rules::ActionKind::CreateContinuousEffect, .. }
                ]
            )
        )), "{text}");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
