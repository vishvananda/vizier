use crate::{compile_json_line, default_ruleset};

pub(crate) fn bestow_aura_preserves_its_attached_flying_grant_with_intrinsic_flying() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000007108","name":"Generic Bestow Flyer","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Enchantment Creature — Demon","oracle_text":"Bestow {3}{B}{B} (If you cast this card for its bestow cost, it's an Aura spell with enchant creature. It becomes a creature again if it's not attached.)\nFlying\nAt the beginning of your upkeep, you lose 1 life.\nEnchanted creature gets +3/+3 and has flying.","power":"3","toughness":"3","keywords":["Flying","Bestow"]}"#;
    let compiled = compile_json_line(source, &default_ruleset().expect("ruleset"))
        .expect("Bestow card compiles");
    let node = compiled
        .abilities
        .iter()
        .find(|ability| {
            ability
                .static_selector
                .as_ref()
                .is_some_and(crate::StaticPermanentSelector::attached_to_source)
        })
        .expect("node attachment selector");
    assert!(node.keywords.contains(&crate::GrantedKeyword::Flying));
    assert!(node.program.operations.iter().any(|operation| matches!(
        operation,
        vizier_rules::Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::ModifyPowerToughness,
            inputs,
        } if matches!(inputs.as_slice(), [power, toughness]
            if node.program.operations.iter().any(|op| matches!(op,
                vizier_rules::Operation::ConstInt { out, value: 3 } if out == power))
            && node.program.operations.iter().any(|op| matches!(op,
                vizier_rules::Operation::ConstInt { out, value: 3 } if out == toughness)))
    )));
}
