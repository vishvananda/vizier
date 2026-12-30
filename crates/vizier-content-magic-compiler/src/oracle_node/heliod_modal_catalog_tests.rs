//! Printed mixed-mode X targets retain their mode-local catalog cardinality.

use super::CompilePath;
use vizier_content_magic::{TargetPredicate, TargetPredicateInput, TargetRelation};

#[test]
fn heliods_intervention_compiles_to_mode_local_x_target_catalog() {
    let source: crate::CardSource = serde_json::from_str(
        r#"{"oracle_id":"e7564d66-767c-4cd9-a5f0-0f2488a4a74b","name":"Heliod's Intervention","layout":"normal","mana_cost":"{X}{W}{W}","type_line":"Instant","oracle_text":"Choose one —\n• Destroy X target artifacts and/or enchantments.\n• Target player gains twice X life.","keywords":[]}"#,
    )
    .unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let spell = catalog
        .abilities
        .iter()
        .find(|ability| ability.traits.contains(&crate::AbilityTrait::SpellAbility))
        .expect("spell ability");
    assert!(
        !spell
            .traits
            .contains(&crate::AbilityTrait::TargetsEqualChosenX)
    );
    let choice = spell.mode_choice.as_ref().expect("printed modes");
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert_eq!(choice.modes.len(), 2);

    let destroy = &choice.modes[0];
    assert_eq!(destroy.ordinal, 1);
    let [group] = destroy.targets.as_slice() else {
        panic!("one destruction group")
    };
    assert_eq!(group.minimum, 0);
    assert!(group.maximum > 0);
    assert!(group.distinct);
    let TargetPredicate::Related {
        relation: TargetRelation::ExactCount(TargetPredicateInput::ChosenX),
        inner,
    } = &group.predicate
    else {
        panic!("mode-local exact X relation")
    };
    let TargetPredicate::PermanentTypes(types) = inner.as_ref() else {
        panic!("artifact or enchantment permanent predicate")
    };
    let artifact = catalog.registries.card_types.id_for("Artifact").unwrap();
    let enchantment = catalog.registries.card_types.id_for("Enchantment").unwrap();
    assert_eq!(types.len(), 2);
    assert!(types.contains(&artifact));
    assert!(types.contains(&enchantment));

    let life = &choice.modes[1];
    assert_eq!(life.ordinal, 2);
    let [group] = life.targets.as_slice() else {
        panic!("one life-gain group")
    };
    assert_eq!((group.minimum, group.maximum), (1, 1));
    assert!(matches!(&group.predicate, TargetPredicate::Player));
}
