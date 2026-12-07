//! Storm is a stack trigger with an immutable cast-time count.
use crate::{AbilityAst, EffectSpec};

pub(super) fn storm() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_cast_copy::cast_trigger(crate::SpellCopySpec::SourceForPriorCasts),
        "keyword.storm",
        "keyword.storm",
    )
}
pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if *effect == EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceOnceWithLoyaltyX) {
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_COPY_SOURCE_SPELL_WITH_LOYALTY_X,
        );
        return true;
    }
    if *effect == EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceOnce) {
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::objects::EFFECT_COPY_SOURCE_SPELL_ONCE,
        );
        return true;
    }
    if *effect != EffectSpec::CopyTargetSpell(crate::SpellCopySpec::SourceForPriorCasts) {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_COPY_SOURCE_SPELL_FOR_PRIOR_CASTS,
    );
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };
    pub(crate) fn oracle_variants_lower_render_and_roundtrip() {
        let rules = default_ruleset().unwrap();
        for text in [
            "Storm",
            "You gain 3 life.\nStorm (When you cast this spell, copy it for each spell cast before it this turn.)",
            "Destroy target land.\nStorm (When you cast this spell, copy it for each spell cast before it this turn. You may choose new targets for the copies.)",
            "Storm\nProliferate.",
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b940", "name":"Generic Cast Copier", "layout":"normal", "type_line":"Instant", "oracle_text":text, "keywords":["Storm"]}).to_string();
            let card = compile_json_line(&source, &rules).unwrap();
            let rules = ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let artifact = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&artifact).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), artifact);
            assert_eq!(loaded.catalog, build_catalog(vec![card], &rules).unwrap());
            let catalog = loaded.catalog;
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&catalog).unwrap();
            assert!(rendered.contains("Storm"));
            if text.starts_with("You gain") {
                assert!(rendered.contains("You gain 3 life."));
            }
            let storm = catalog
                .abilities
                .iter()
                .find(|ability| {
                    ability.trigger.as_ref().is_some_and(|trigger| {
                        trigger.captures == [crate::TriggerCapture::PriorSpellsCastThisTurn]
                    })
                })
                .unwrap();
            assert_eq!(storm.active_zones.zones, [crate::AbilityZone::Stack]);
            let mut malformed = catalog.clone();
            malformed.abilities[usize::try_from(storm.id.index()).unwrap()]
                .trigger
                .as_mut()
                .unwrap()
                .controller_scope = crate::TriggerControllerScope::Any;
            assert!(
                !RulesTextRenderer::new(&malformed, ReminderPolicy::None)
                    .render_card(malformed.cards[0].id)
                    .is_complete()
            );
        }
    }
}
