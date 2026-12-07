//! Replicate binds a repeatable casting cost to its own cast trigger (CR 702.56).
use crate::{AbilityAst, CatalogError, EffectSpec, SpellCopySpec};

pub(super) fn replicate(
    cost: vizier_content_magic::ReplicateCost<crate::ManaCostExpr>,
) -> (AbilityAst, &'static str, &'static str) {
    let ast =
        crate::compiler_cast_copy::cast_trigger(SpellCopySpec::SourceForReplicatePayments(cost));
    (ast, "keyword.replicate", "keyword.replicate")
}

pub(super) fn register_capture(
    catalog: &mut vizier_content_magic::CatalogAssembler,
    spec: &crate::AbilitySpec,
    trigger: &mut Option<vizier_content_magic::TriggerDefinition>,
) -> Result<(), CatalogError> {
    let [EffectSpec::CopyTargetSpell(SpellCopySpec::SourceForReplicatePayments(cost))] =
        spec.effects.as_slice()
    else {
        return Ok(());
    };
    let cost = match cost {
        vizier_content_magic::ReplicateCost::Mana(mana) => {
            let id = crate::CostExprId::from_index(
                u32::try_from(catalog.cost_count()).map_err(|_| CatalogError::InvalidReference)?,
            );
            catalog.push_cost(mana.clone());
            vizier_content_magic::ReplicateCost::Mana(id)
        }
        vizier_content_magic::ReplicateCost::Energy(count) => {
            vizier_content_magic::ReplicateCost::Energy(*count)
        }
    };
    trigger
        .as_mut()
        .ok_or(CatalogError::InvalidReference)?
        .captures = vec![crate::TriggerCapture::ReplicatePayments(cost)];
    Ok(())
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::CopyTargetSpell(SpellCopySpec::SourceForReplicatePayments(cost)) = effect
    else {
        return false;
    };
    if let vizier_content_magic::ReplicateCost::Energy(count) = cost {
        hash.bytes(b"replicate-energy-cost-v1");
        hash.u32(u32::from(*count));
        return true;
    }
    let vizier_content_magic::ReplicateCost::Mana(cost) = cost else {
        unreachable!()
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_COPY_SOURCE_SPELL_FOR_REPLICATE_PAYMENTS,
    );
    crate::hash::hash_mana_cost(hash, cost);
    true
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn oracle_costs_lower_render_and_roundtrip() {
        super::energy_tests::energy_costs_lower_render_and_roundtrip();
        for (i, text) in [
            "Replicate {1}{U} (When you cast this spell, copy it for each time you paid its replicate cost.)\nDraw a card.",
            "Destroy target artifact.\nReplicate {R}",
            "Replicate {2}{U}\nReturn target creature to its owner's hand.",
            "Replicate {0}\nReplicate {W/U}\nYou gain 1 life.",
        ].iter().enumerate() {
            let source = serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-{:012}", 99100+i),"name":"Generic Repeated Spell","layout":"normal","type_line":"Sorcery","mana_cost":"{1}","oracle_text":text,"keywords":["Replicate"]}).to_string();
            let card = crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
            let evidence = crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let catalog = loaded.catalog;
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None).render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(report.plain_text(&catalog).unwrap().contains("Replicate"));
        }
    }
}

#[cfg(test)]
#[path = "compiler_replicate_energy_tests.rs"]
mod energy_tests;
