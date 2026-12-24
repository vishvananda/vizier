//! Return a variable group of graveyard attachment cards onto an attached host.
use crate::{
    AbilityKind, AbilitySpec, AbilityZone, EffectPrimitive, EffectSpec, TargetSpecPredicate,
    TriggerEventKind, TriggerSubject, ZoneMoveDestination,
};
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, Program};

const SUBTYPES: [&str; 2] = ["Aura", "Equipment"];

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [target] = spec.targets.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || target.minimum != 0
        || target.maximum != MAXIMUM_BOUNDED_ITEMS
        || target.predicate
            != (TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: AbilityZone::Graveyard,
                subtypes: SUBTYPES
                    .iter()
                    .map(|subtype| (*subtype).to_owned())
                    .collect(),
            })
        || !spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == TriggerEventKind::ZoneChange
                && trigger.subject == TriggerSubject::Source
                && trigger.from_zone.is_none()
                && trigger.to_zone == Some(AbilityZone::Battlefield)
        })
        || spec.effects
            != [
                EffectSpec::Primitive(EffectPrimitive::MoveTarget(
                    ZoneMoveDestination::SourceControllerBattlefield.into(),
                )),
                EffectSpec::AttachTargetToTarget,
            ]
    {
        return None;
    }

    Some(vizier_content_magic::attachment_return_program::program())
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn generic_attachment_return_card_compiles_and_renders() {
        let oracle = "Enchant creature you control\nWhen this Aura enters, return any number of target Aura and/or Equipment cards from your graveyard to the battlefield attached to enchanted creature.\nEnchanted creature gets +1/+1 for each Aura and Equipment attached to it.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000710",
            "name": "Generic Attached Recovery",
            "layout": "normal",
            "mana_cost": "{3}{W}{W}",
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
