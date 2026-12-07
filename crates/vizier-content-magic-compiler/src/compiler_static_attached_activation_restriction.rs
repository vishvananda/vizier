#[cfg(test)]
pub(crate) mod tests {
    use crate::{EffectSpec, PermanentType, StaticPermanentEffect};

    pub(crate) fn attached_permanent_activated_ability_restriction_is_typed_and_renderable() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008701",
            "name": "Generic Activation Restraint",
            "layout": "normal",
            "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature's activated abilities can't be activated.",
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &rules).expect("Aura compiles");
        let ability = &compiled.abilities[1];
        assert_eq!(
            ability.syntax_form,
            "static.attached_activated_ability_restriction"
        );
        assert_eq!(
            ability.mechanic_id,
            "continuous.attached_permanent_restriction"
        );
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                if selector.attached_to_source()
                    && selector.permanent_types == [PermanentType::Creature]
                    && effects == &[StaticPermanentEffect::RestrictActivatedAbilities]
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&bytes).expect("cardpack");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), bytes);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).expect("plain text"),
            "Enchant creature\nEnchanted creature's activated abilities can't be activated."
        );
    }
}
