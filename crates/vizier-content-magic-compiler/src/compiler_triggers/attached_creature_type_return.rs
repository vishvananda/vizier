//! Reins-style return and reattach when the enchanted creature dies.

#[cfg(test)]
use crate::AbilityAst;
use crate::{
    AbilityKind, AbilitySpec, AbilityZone, EffectRecipient, EffectSpec, ObjectSetSelector,
    PermanentType, TriggerControllerScope, TriggerPlayer, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{Program, RegionKind};

#[cfg(test)]
const MECHANIC: &str = "attachment.shared_type_recovery";

#[cfg(test)]
pub(crate) fn shared_type_return() -> (AbilityAst, &'static str, &'static str) {
    let effect = EffectSpec::MayAttachObject {
        player: TriggerPlayer::AbilityController,
        source: EffectRecipient::Source,
        selector: battlefield_creatures(),
    };
    (
        crate::compiler_triggers::event_ast::zone_change_effect_trigger_ast(
            crate::compiler_triggers::event_ast::ZoneChangeTriggerParts {
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: ZoneChangeReasonFilter::DiesOrExiled,
                permanent_types: vec![PermanentType::Creature],
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
            },
            None,
            effect,
        ),
        MECHANIC,
        MECHANIC,
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::MayAttachObject {
            player: TriggerPlayer::AbilityController,
            source: EffectRecipient::Source,
            selector,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || selector != &battlefield_creatures()
        || trigger.event != crate::TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.zone_change_reason != ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter
            != Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.exclude_source
    {
        return None;
    }
    Some(vizier_content_magic::attached_shared_type_return::program())
}

fn battlefield_creatures() -> ObjectSetSelector {
    ObjectSetSelector {
        color: None,
        color_negated: false,
        region: RegionKind::Battlefield,
        region_owner: None,
        permanent_types: vec![PermanentType::Creature],
        controller: None,
        owner: None,
        required_subtypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        nontoken: false,
        tapped: None,
        tap_history: crate::ObjectSetTapHistory::Any,
        original_expansion: None,
        exclude_source: false,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_creature_death_return_is_optional_and_uses_shared_type_candidates() {
        let (ast, _, _) = shared_type_return();
        let spec = AbilitySpec::from_ast(&ast);
        assert_eq!(
            lower(&spec),
            Some(vizier_content_magic::attached_shared_type_return::program())
        );
    }

    pub(crate) fn generic_reins_compiles_and_renders_without_card_identity() {
        let oracle = "Enchant creature\nEnchanted creature gets +2/+2.\nWhen enchanted creature dies, you may return this card from your graveyard to the battlefield attached to a creature that shares a creature type with that creature.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000712",
            "name": "Generic Shared-Type Return Aura",
            "layout": "normal",
            "mana_cost": "{2}{G}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": oracle,
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("compile generic Aura");
        let catalog = crate::compile_catalog(
            &ruleset,
            vec![compiled.clone()],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .expect("catalog")
        .catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("text"), oracle);
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let loaded = crate::load_cardpack(&bytes).expect("load typed artifact");
        assert_eq!(crate::encode_cardpack(&loaded).expect("encode"), bytes);
    }
}
