use super::creature_selector;
use crate::{ManaColor, StaticObjectRelation};

pub(crate) fn other_color_power_toughness_excludes_only_the_source() {
    assert_color_modifiers("Other ", false, StaticObjectRelation::OtherThanSource);
}

pub(crate) fn noncolor_power_toughness_excludes_creatures_of_that_color() {
    assert_color_modifiers("Non", true, StaticObjectRelation::Any);
}

fn assert_color_modifiers(prefix: &str, color_negated: bool, relation: StaticObjectRelation) {
    let ruleset = crate::default_ruleset().expect("ruleset");
    for (color_word, color, power, toughness) in [
        ("white", ManaColor::White, -1, -1),
        ("blue", ManaColor::Blue, 1, 1),
        ("black", ManaColor::Black, 2, -1),
        ("red", ManaColor::Red, 0, 2),
        ("green", ManaColor::Green, 3, 1),
    ] {
        let text = format!("{prefix}{color_word} creatures get {power:+}/{toughness:+}.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-0000-0000-000000000001",
            "name": "Generic Color Modifier",
            "layout": "normal",
            "type_line": "Enchantment",
            "oracle_text": text,
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
        let mut selector = creature_selector(color, color_negated);
        selector.object_relation = relation;
        assert_eq!(compiled.abilities.len(), 1);
        assert_eq!(
            compiled.abilities[0].static_selector.as_ref(),
            Some(&selector),
            "{text}"
        );
        assert_eq!(
            crate::decode_static_operation(&compiled.abilities[0].program),
            Ok(crate::StaticOperation::ModifyPowerToughness {
                power,
                toughness,
                keyword: None
            }),
            "{text}"
        );
    }
}
