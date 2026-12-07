use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};

pub(crate) fn attack_if_able(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                duration: EffectDuration::UntilEndOfTurn,
                recipient: EffectRecipient::AttachedObject,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.attached_creature_attacks_this_turn_if_able",
        "attack.attached_creature_this_turn_if_able",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};

    pub(crate) fn compiles_nettling_curse_trigger_and_activated_attack_requirement() {
        let source = r#"{"oracle_id":"93d575b3-0fff-4fc6-85c6-3a8a9d672d6f","name":"Nettling Curse","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature attacks or blocks, its controller loses 3 life.\n{1}{R}: Enchanted creature attacks this turn if able.","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Nettling Curse compiles");

        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.subject == crate::TriggerSubject::AttachedObject
                    && trigger.additional_events == [crate::TriggerEventKind::BecomesBlocking]
                    && effects.len() == 1
        )));

        assert!(compiled.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::ActivatedEffects {
                duration: Some(EffectDuration::UntilEndOfTurn),
                effects,
                ..
            } if effects == &[EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::AttackIfAble,
                duration: EffectDuration::UntilEndOfTurn,
                recipient: EffectRecipient::AttachedObject,
            }]
        )));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
            .expect("Nettling Curse draft evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Nettling Curse cardpack artifact");
        crate::load_cardpack(&artifact).expect("Nettling Curse cardpack loads");
    }
}
