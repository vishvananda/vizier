use crate::{
    AbilityAst, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec, PermanentType,
    SourceTapCondition, TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject,
};

pub(crate) fn attached_damage_control() -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::Damage,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::AttachedDamageRecipientObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: EffectPlayer::AbilityController,
            }],
            duration: Some(EffectDuration::WhileSource),
        },
        "trigger.attached_creature_damage_control_other_creature",
        "trigger.attached_creature_damage_control_recipient_while_source",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec};

    pub(crate) fn attached_damage_control_compiles_and_renders() {
        let text = "Enchant creature\nWhenever enchanted creature deals damage to a creature, gain control of the other creature for as long as this Aura remains on the battlefield.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f715",
            "name": "Generic Damage Control Aura",
            "layout": "normal",
            "mana_cost": "{U}{U}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile Aura");
        assert!(matches!(
            compiled.abilities.last().map(|ability| &ability.ast),
            Some(AbilityAst::TriggeredEffects { effects, duration, .. })
                if effects == &[EffectSpec::SetController {
                    recipient: EffectRecipient::Target,
                    controller: EffectPlayer::AbilityController,
                }]
                && duration == &Some(EffectDuration::WhileSource)
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        assert_eq!(crate::encode_cardpack(&pack).expect("reencode"), artifact);
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).expect("rules text"),
            text
        );
        let mut mutant = pack.catalog.clone();
        let resolution = mutant
            .abilities
            .iter()
            .find(|ability| ability.trigger.is_some())
            .unwrap()
            .programs
            .resolution
            .unwrap();
        let program = &mut mutant.programs[usize::try_from(resolution.index()).unwrap()];
        let subject = program.parameters[0];
        let vizier_rules::Operation::Query { inputs, .. } = &mut program.operations[1] else {
            panic!("source presence guard");
        };
        inputs[0] = subject;
        let report = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(
            !report.is_complete(),
            "guarding the recipient does not retain the Aura interval"
        );
    }
}
