#[cfg(test)]
use crate::{
    AbilityAst, AbilityZone, EffectPrimitive, EffectSpec, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject, ZoneMoveDestination,
};

#[cfg(test)]
pub(crate) fn return_from_graveyard_or_exile(
    object: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::DiesOrExiled,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Primitive(
                EffectPrimitive::MoveResolutionObject {
                    object,
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                    entry: None,
                },
            )],
        ),
        "trigger.attached_permanent_dies_or_is_exiled_return_under_control",
        "zone.return_attached_permanent_from_graveyard_or_exile",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        AbilityAst, AbilityZone, EffectPrimitive, EffectSpec, TriggerControllerScope,
        TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter, ZoneMoveDestination,
    };

    pub(crate) fn attached_permanent_death_or_exile_returns_the_captured_object() {
        let (ast, _, _) = super::return_from_graveyard_or_exile(0);
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("expected triggered effects");
        };
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
        assert_eq!(trigger.from_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, None);
        assert_eq!(
            trigger.zone_change_reason,
            ZoneChangeReasonFilter::DiesOrExiled
        );
        assert_eq!(trigger.controller_scope, TriggerControllerScope::Any);
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert_eq!(trigger.object_filter, None);
        assert_eq!(
            effects,
            [EffectSpec::Primitive(
                EffectPrimitive::MoveResolutionObject {
                    object: 0,
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                    entry: None,
                }
            )]
        );
    }

    pub(crate) fn kaya_ghostform_compiles_creature_and_planeswalker_return_trigger() {
        let source = r#"{"oracle_id":"b15c6203-6311-44eb-916d-a4c271960c74","name":"Kaya's Ghostform","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature or planeswalker you control\nWhen enchanted permanent dies or is put into exile, return that card to the battlefield under your control.","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("default ruleset"))
                .expect("Kaya's Ghostform");
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence).expect("cardpack");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("encode"), artifact);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        let input: serde_json::Value = serde_json::from_str(source).unwrap();
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            input["oracle_text"].as_str().unwrap()
        );
    }
}
