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
    let compiled = crate::compile_json_line(&source, &rules).expect("compile Aura selector");
    assert!(matches!(
        compiled.abilities[0].spec.targets.as_slice(),
        [target] if matches!(
            &target.predicate,
            TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_supertypes,
                ..
            } if required_types == &[PermanentType::Creature]
                && required_supertypes == &["Legendary"]
        )
    ));
    assert_eq!(Supertype::Legendary.oracle_name(), "Legendary");
}
