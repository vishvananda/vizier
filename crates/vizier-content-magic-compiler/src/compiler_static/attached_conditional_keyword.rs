#[cfg(test)]
pub(super) mod tests {
    use crate::{AbilityAst, EffectCondition, EffectSpec, ManaColor, PermanentSetColor};

    pub(crate) fn attached_conditional_keywords_compile_and_render() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000927",
            "name": "Generic Conditional Runemark",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": "{2}{B}",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature gets +2/+2.\nEnchanted creature has deathtouch as long as you control a green or blue permanent."
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).expect("card compiles");
        assert!(
            matches!(&compiled.abilities[2].ast, AbilityAst::StaticEffects { effects, .. }
            if matches!(effects.as_slice(), [EffectSpec::Conditional {
                condition: EffectCondition::ObjectSetNonEmpty(predicate),
                effect, otherwise: None,
            }] if predicate.color == Some(PermanentSetColor::AnyOfTwo(ManaColor::Green, ManaColor::Blue))
                && predicate.controller == Some(crate::EffectRecipient::AbilityController)
                && matches!(effect.as_ref(), EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                    if effects == &[crate::StaticPermanentEffect::GrantKeyword(crate::GrantedKeyword::Deathtouch)])))
        );

        crate::compiler::assert_packet_artifact_round_trip(&source);
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered rules text"),
            "Enchant creature\nEnchanted creature gets +2/+2.\nEnchanted creature has deathtouch as long as you control a green or blue permanent."
        );
    }
}
