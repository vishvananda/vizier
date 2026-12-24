#[cfg(test)]
use crate::EffectSpec;
#[cfg(test)]
use crate::{CardTypeChangeMode, PermanentType, StaticPermanentEffect};

#[cfg(test)]
fn land_type(subtype: &str, type_change: CardTypeChangeMode) -> StaticPermanentEffect {
    StaticPermanentEffect::ChangeCardTypes {
        card_types: vec![PermanentType::Land],
        subtype: Some(subtype.to_owned()),
        type_change,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn compiles_and_renders_attached_land_types() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f904",
            "name":"Generic Basic Land Aura",
            "layout":"normal",
            "mana_cost":"{G}",
            "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant land\nEnchanted land is a Mountain, Forest, and Plains.",
            "keywords":["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("land type Aura");
        assert!(matches!(
            compiled.abilities[1].spec.effects.as_slice(),
            [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                if selector.attached_to_source() && effects.as_slice() == [
                    land_type("Mountain", CardTypeChangeMode::ReplaceLandSubtypes),
                    land_type("Forest", CardTypeChangeMode::RetainExisting),
                    land_type("Plains", CardTypeChangeMode::RetainExisting),
                ]
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Aura catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Enchant land\nEnchanted land is a Mountain, Forest, and Plains."
        );
    }
}
