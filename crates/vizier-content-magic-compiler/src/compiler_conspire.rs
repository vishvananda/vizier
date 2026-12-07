//! CR 702.78: one optional casting payment and one cast trigger per instance.
use crate::{AbilityAst, CatalogError, EffectSpec, SpellCopySpec};

pub(super) fn conspire() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::compiler_cast_copy::cast_trigger(SpellCopySpec::SourceForConspirePayment),
        "keyword.conspire",
        "keyword.conspire",
    )
}

pub(super) fn register_capture(
    spec: &crate::AbilitySpec,
    trigger: &mut Option<vizier_content_magic::TriggerDefinition>,
) -> Result<(), CatalogError> {
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::CopyTargetSpell(
            SpellCopySpec::SourceForConspirePayment
        )]
    ) {
        trigger
            .as_mut()
            .ok_or(CatalogError::InvalidReference)?
            .captures = vec![crate::TriggerCapture::ConspirePaid];
    }
    Ok(())
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if !matches!(
        effect,
        EffectSpec::CopyTargetSpell(SpellCopySpec::SourceForConspirePayment)
    ) {
        return false;
    }
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_COPY_SOURCE_SPELL_FOR_CONSPIRE_PAYMENT,
    );
    true
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_instances_lower_render_and_roundtrip() {
        for (index, text) in [
            "Conspire\nYou gain 3 life.",
            "Destroy target artifact or enchantment.\nConspire (As you cast this spell, you may tap two untapped creatures you control that share a color with it. When you do, copy it and you may choose a new target for the copy.)",
            "Conspire\nConspire\nDraw a card.",
        ].iter().enumerate() {
            let source = serde_json::json!({"oracle_id": format!("00000000-0000-4000-8000-{:012}", 99160+index), "name":"Generic Conspire Contract", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{U/B}", "oracle_text":text, "keywords":["Conspire"]}).to_string();
            let compiled = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let catalog = loaded.catalog;
            assert_eq!(catalog.abilities.iter().filter(|a| a.trigger.as_ref().is_some_and(|t| t.captures == [crate::TriggerCapture::ConspirePaid])).count(), if index == 2 { 2 } else { 1 });
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::Standard).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(report.plain_text(&catalog).unwrap().contains("Conspire"));
            let mut malformed = catalog.clone();
            let a = malformed.abilities.iter_mut().find(|a| a.trigger.as_ref().is_some_and(|t| t.captures == [crate::TriggerCapture::ConspirePaid])).unwrap();
            a.trigger.as_mut().unwrap().controller_scope = crate::TriggerControllerScope::Any;
            assert!(!crate::RulesTextRenderer::new(&malformed, crate::ReminderPolicy::None).render_card(malformed.cards[0].id).is_complete());
        }
    }
}
