#[cfg(test)]
pub(super) mod tests {
    use crate::{AbilityAst, EffectSpec, GrantedKeyword, PermanentType, StaticPermanentEffect};

    pub(crate) fn attached_human_condition_grants_trample_and_roundtrips() {
        let rules = crate::default_ruleset().expect("ruleset");
        let oracle_text = "Enchant creature\nEnchanted creature gets +3/+3.\nAs long as enchanted creature is a Human, it has trample.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001204",
            "name": "Generic Human Training Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"]
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let compiled = crate::compile_json_line(&source, &rules).unwrap_or_else(|failure| {
            panic!("compile Human condition: {:#?}", failure.diagnostics)
        });
        let grant = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "continuous.attached_keywords")
            .expect("conditional keyword ability");
        assert!(matches!(
            &grant.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticSelectedPermanentEffects {
                    selector,
                    effects,
                }] if selector.permanent_types == [PermanentType::Creature]
                    && selector.subtypes == ["Human"]
                    && selector.attached_to_source()
                    && effects == &[StaticPermanentEffect::GrantKeyword(GrantedKeyword::Trample)])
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
