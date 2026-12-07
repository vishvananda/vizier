#[cfg(test)]
use super::{AbilityAst, CardTypeChangeMode, EffectSpec, PermanentType, StaticPermanentEffect};

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(crate) fn attached_artifact_base_characteristics_compile_render_and_retain_types() {
        let rules = crate::default_ruleset().expect("ruleset");
        let oracle_text = "Enchant artifact\nEnchanted artifact is a creature with base power and toughness 5/5 in addition to its other types.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001203",
            "name": "Generic Artifact Animation Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_json_line(&source, &rules)
            .unwrap_or_else(|failure| panic!("compile artifact Aura: {:#?}", failure.diagnostics));
        let effect = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "continuous.attached_characteristics")
            .expect("attached characteristic effect");
        assert!(matches!(
            &effect.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticSelectedPermanentEffects {
                    selector,
                    effects,
                }] if selector.permanent_types == [PermanentType::Artifact]
                    && selector.attached_to_source()
                    && effects == &[
                        StaticPermanentEffect::ChangeCardTypes {
                            card_types: vec![PermanentType::Creature],
                            subtype: None,
                            type_change: CardTypeChangeMode::RetainExisting,
                        },
                        StaticPermanentEffect::SetBasePowerToughness {
                            power: 5,
                            toughness: 5,
                        },
                    ])
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("link Aura ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("build catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("plain text"),
            oracle_text
        );
    }
}
