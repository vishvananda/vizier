//! Destruction triggers for damage to, or tapping of, an enchanted creature.

#[cfg(test)]
use crate::{
    AbilityAst, SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSpec,
};
use crate::{EffectRecipient, EffectSpec, TriggerSubject};

#[cfg(test)]
pub(crate) fn trigger() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::PermanentTapped,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: vec![TriggerEventKind::Damage],
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::DamageRecipientAttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::DestroyObject {
                recipient: EffectRecipient::TriggerEventObject,
                regeneration_allowed: true,
            }],
        ),
        "trigger.attached_creature_tapped_or_damaged_destroy",
        "trigger.attached_object_event_destroy",
    )
}

pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered
        && spec.trigger.as_ref()?.subject == TriggerSubject::DamageRecipientAttachedObject
        && spec.effects.as_slice()
            == [EffectSpec::DestroyObject {
                recipient: EffectRecipient::TriggerEventObject,
                regeneration_allowed: true,
            }])
    .then(vizier_content_magic::attached_destroy_damage_program::destroy_subject)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_creature_tap_or_damage_destroys_only_that_creature() {
        let (ast, syntax, mechanic) = trigger();
        assert_eq!(
            syntax,
            "trigger.attached_creature_tapped_or_damaged_destroy"
        );
        assert_eq!(mechanic, "trigger.attached_object_event_destroy");
        let spec = crate::AbilitySpec::from_ast(&ast);
        let trigger = spec.trigger.expect("trigger spec");
        assert_eq!(trigger.event, TriggerEventKind::PermanentTapped);
        assert_eq!(trigger.additional_events, [TriggerEventKind::Damage]);
        assert_eq!(
            trigger.subject,
            TriggerSubject::DamageRecipientAttachedObject
        );
        assert_eq!(
            spec.effects,
            [EffectSpec::DestroyObject {
                recipient: EffectRecipient::TriggerEventObject,
                regeneration_allowed: true,
            }]
        );
    }

    pub(crate) fn cryoshatter_oracle_text_compiles_without_identity_dispatch() {
        let source = serde_json::json!({
            "oracle_id": "865715e9-6759-4e01-803d-702c959e386e",
            "name": "Cryoshatter",
            "layout": "normal",
            "mana_cost": "{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature gets -5/-0.\nWhen enchanted creature becomes tapped or is dealt damage, destroy it.",
            "set": "EOE",
            "collector_number": "53",
            "keywords": ["Enchant"]
        });
        let ruleset = crate::default_ruleset().expect("reviewed ruleset");
        let source = source.to_string();
        let card =
            crate::compile_oracle_fixture(&source, &ruleset).expect("combined trigger compiles");
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).expect("combined trigger passes catalog admission");
        for extra in [
            TriggerEventKind::BecomesUntapped,
            TriggerEventKind::ZoneChange,
        ] {
            let mut altered = pack.catalog.clone();
            let trigger = altered
                .abilities
                .iter_mut()
                .find_map(|ability| ability.trigger.as_mut())
                .unwrap();
            trigger.additional_events = vec![extra];
            assert!(
                crate::catalog_ability_shapes(&altered).is_err(),
                "unrelated event rejected"
            );
        }
    }
    pub(crate) fn attachment_rendering_refuses_unrendered_trigger_axes() {
        let sources = include_str!("../../../../fixtures/cards/foundation/aura-event-packet.jsonl");
        let ruleset = crate::default_ruleset().unwrap();
        for source in sources.lines() {
            let compiled = crate::compile_oracle_fixture(source, &ruleset).unwrap();
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let render = |catalog: &crate::DefinitionCatalog| {
                crate::RulesTextRenderer::new(catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id)
            };
            let report = render(&catalog);
            assert!(report.is_complete(), "{:?}", report.errors);
            let row: serde_json::Value = serde_json::from_str(source).unwrap();
            let rendered = report.plain_text(&catalog).unwrap();
            assert_eq!(rendered, row["oracle_text"].as_str().unwrap());

            for (index, ability) in catalog.abilities.iter().enumerate() {
                let mechanic = &catalog
                    .registries
                    .mechanics
                    .get(ability.mechanic)
                    .unwrap()
                    .external_id;
                if !matches!(
                    mechanic.as_str(),
                    "trigger.attached_object_event_destroy"
                        | "trigger.attached_land_tap_damage_reattach"
                        | "trigger.last_source_counter_removed_attached_destroy_damage"
                        | "trigger.attached_land_tap_source_counter_removal"
                ) {
                    continue;
                }
                let mut optional = catalog.clone();
                optional.abilities[index]
                    .traits
                    .insert(crate::AbilityTrait::OptionalResolution);
                assert!(
                    !render(&optional).is_complete(),
                    "{mechanic}: unrendered optional instruction"
                );
                for axis in 0..3 {
                    let mut altered = catalog.clone();
                    let trigger = altered.abilities[index].trigger.as_mut().unwrap();
                    match axis {
                        0 => {
                            trigger.activation_cost_filter =
                                crate::TriggerActivationCostFilter::TapsSource;
                        }
                        1 => {
                            trigger.activation_kind_filter =
                                crate::TriggerActivationKindFilter::Mana;
                        }
                        2 => trigger.zone_change_reason = crate::ZoneChangeReasonFilter::Discard,
                        _ => unreachable!(),
                    }
                    assert!(
                        !render(&altered).is_complete(),
                        "{mechanic}: unrendered axis {axis}"
                    );
                }
            }
        }
    }
}
