use crate::{CardTypeChangeMode, EffectSpec, ManaColor, PermanentType, StaticPermanentEffect};

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn compiles_and_renders_attached_land_characteristics() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f903",
            "name":"Generic Land Characteristic Aura",
            "layout":"normal",
            "mana_cost":"{2}{G}{G}",
            "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant land\nEnchanted land is a 5/6 green Treefolk creature that's still a land.",
            "keywords":["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("land characteristic Aura");
        assert!(matches!(
            compiled.abilities[1].spec.effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                if selector.attached_to_source()
                    && selector.permanent_types == [PermanentType::Land]
                    && effects.as_slice() == [
                        StaticPermanentEffect::ChangeCardTypes {
                            card_types: vec![PermanentType::Creature, PermanentType::Land],
                            subtype: Some("Treefolk".to_owned()),
                            type_change: CardTypeChangeMode::RetainExisting,
                        },
                        StaticPermanentEffect::SetColors(vec![ManaColor::Green]),
                        StaticPermanentEffect::SetBasePowerToughness { power: 5, toughness: 6 },
                    ]
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Aura catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }
}
