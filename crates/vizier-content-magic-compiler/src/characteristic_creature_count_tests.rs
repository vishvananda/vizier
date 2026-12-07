use crate::{AbilityZone, CharacteristicCount, CharacteristicExpression, StaticOperation};

pub(super) fn creature_counts_compile_decode_render_and_round_trip() {
    let ruleset = crate::default_ruleset().unwrap();
    for (name, printed_name) in [
        ("Generic Creature Counter", "Generic Creature Counter"),
        ("Generic Mage, Creature Counter", "Generic Mage"),
        (
            "Generic Mage, Creature Counter",
            "Generic Mage, Creature Counter",
        ),
        ("Generic Colossus", "Generic Colossus"),
    ] {
        let text = format!(
            "{printed_name}'s power and toughness are each equal to the number of creatures you control."
        );
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000004017",
            "name": name, "layout": "normal", "type_line": "Creature — Elemental",
            "oracle_text": text, "power": "*", "toughness": "*",
        });
        let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
        let ability = compiled.abilities.last().unwrap();
        let expression =
            CharacteristicExpression::Count(CharacteristicCount::SourceControllerCreatures);
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(StaticOperation::DefinePowerToughness {
                power: Some(expression.clone()),
                toughness: Some(expression),
            })
        );
        assert_eq!(ability.spec.active_zones, [AbilityZone::Any]);
        assert_eq!(
            ability
                .program
                .operations
                .iter()
                .filter(|op| matches!(
                    op,
                    vizier_rules::Operation::Query {
                        kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                        ..
                    }
                ))
                .count(),
            1
        );
        assert!(
            ability
                .program
                .operations
                .iter()
                .all(|op| !matches!(op, vizier_rules::Operation::NativeCall { .. }))
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        assert_eq!(
            rendered,
            format!(
                "{printed_name}'s power and toughness are each equal to the number of creatures you control."
            )
        );
    }
}
