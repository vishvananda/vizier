use crate::{CharacteristicCount, CharacteristicValues, EffectPrimitive, EffectSpec};
use vizier_content_text::effect::CountBasis;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_controller_hand_size_scales_and_renders_without_card_identity() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000f903",
            "name":"Generic Controller Hand Size Aura",
            "layout":"normal",
            "mana_cost":"{3}{W}{U}",
            "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant creature\nEnchanted creature gets +1/+1 for each card in its controller's hand.",
            "keywords":["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("hand-size Aura");
        let ability = &compiled.abilities[1];
        assert_eq!(
            ability.syntax_form,
            "static.attached_controller_hand_size_power_toughness"
        );
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(EffectPrimitive::ScaleCharacteristics {
                changes: CharacteristicValues { values: [1, 1], .. },
                count: CountBasis::SubjectMeasure(CharacteristicCount::SourceControllerHandSize),
                selector,
            })] if selector.attached_to_source()
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("Aura catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rules text"),
            "Enchant creature\nEnchanted creature gets +1/+1 for each card in its controller's hand."
        );
    }
}
