#[cfg(test)]
pub(crate) mod tests {
    use crate::{EffectRecipient, EffectSpec};

    pub(crate) fn aura_entry_mills_its_controllers_cards_and_renders_without_card_identity() {
        let oracle = "Enchant creature\nWhen this Aura enters, mill two cards.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000001",
            "name": "Generic Aura Miller",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_json_line(&source.to_string(), &ruleset).expect("Aura trigger compiles");
        assert!(compiled.abilities.iter().any(|ability| matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::Mill {
                count: crate::NumberExpr::Constant(2),
                recipient: EffectRecipient::AbilityController,
            })]
        )));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered text"),
            oracle
        );
    }
}
