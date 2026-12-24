use crate::{EffectCondition, EffectSpec, PermanentType};

pub(super) fn compiles_and_renders_generic_oracle_stat_and_keyword_grants() {
    let ruleset = crate::default_ruleset().unwrap();
    for (type_line, modifier) in [
        ("Creature", "gets +2/+2"),
        ("Artifact Creature", "gets +1/+3"),
        ("Artifact Creature", "has flying"),
        ("Creature", "gets +2/+2 and has flying"),
        ("Creature", "gets +4/+4 and has trample"),
    ] {
        let text = format!(
            "Metalcraft — As long as you control three or more artifacts, this creature {modifier}."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000991", "name": "Generic Metalcraft Subject",
            "layout": "normal", "type_line": type_line, "oracle_text": text,
            "keywords": ["Metalcraft"], "power": "2", "toughness": "4"
        });
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
        assert_eq!(
            compiled.abilities.len(),
            1,
            "ability word has no intrinsic keyword"
        );
        let ability = &compiled.abilities[0];
        let condition = ability
            .static_condition
            .as_ref()
            .or({
                if let [EffectSpec::Conditional { condition, .. }] = ability.spec.effects.as_slice()
                {
                    Some(condition)
                } else {
                    None
                }
            })
            .expect("metalcraft condition");
        assert!(
            matches!(condition, EffectCondition::ObjectSetCountAtLeast { selector, count: 3 }
            if selector.permanent_types == [PermanentType::Artifact]
                && selector.controller == Some(crate::EffectRecipient::AbilityController))
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}

pub(super) fn compiles_and_renders_trailing_metalcraft_condition_for_controlled_creatures() {
    let ruleset = crate::default_ruleset().unwrap();
    for modifier in [
        "This creature gets +2/+2",
        "This creature has flying",
        "This creature gets +2/+2 and has flying",
        "Creatures you control get +3/+0",
        "Other creatures you control get +1/+2",
    ] {
        let text =
            format!("Metalcraft — {modifier} as long as you control three or more artifacts.");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000992",
            "name": "Generic Metalcraft Army",
            "layout": "normal",
            "type_line": "Creature",
            "oracle_text": text,
            "keywords": ["Metalcraft"],
            "power": "2",
            "toughness": "2"
        });
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        assert_eq!(rendered, text);
    }
}
