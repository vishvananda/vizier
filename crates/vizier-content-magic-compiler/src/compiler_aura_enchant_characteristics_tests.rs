use crate::{PermanentType, Supertype, TargetSpecPredicate};

pub(crate) fn enchant_legendary_creature_requires_both_typed_characteristics() {
    let rules = crate::default_ruleset().expect("ruleset");
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000af01",
        "name": "Generic Legendary Creature Aura",
        "layout": "normal",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant legendary creature",
        "keywords": ["Enchant"]
    })
    .to_string();
    let compiled =
        crate::compiler::compile_oracle_fixture(&source, &rules).expect("compile Aura selector");
    let [target] = compiled.abilities[0].spec.targets.as_slice() else {
        panic!("one Aura target");
    };
    let TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: vizier_rules::ObjectPredicate::All(parts),
        inputs,
    } = &target.predicate
    else {
        panic!("expected legendary creature predicate");
    };
    assert!(inputs.is_empty());
    assert_eq!(parts.len(), 2);
    assert!(parts.contains(&vizier_rules::ObjectPredicate::CardTypes(
        PermanentType::Creature.runtime_bit(),
    )));
    assert!(parts.contains(&vizier_rules::ObjectPredicate::Supertype(
        Supertype::Legendary.runtime_tag(),
    )));
}
