#[cfg(test)]
pub(crate) mod tests {
    use crate::AbilityAst;
    use vizier_rules::{
        ActionKind, CapturedRuleKind, DurationKind, Operation, ProposalKind, QueryKind,
    };

    pub(crate) fn compiles_nettling_curse_trigger_and_activated_attack_requirement() {
        let source = r#"{"oracle_id":"93d575b3-0fff-4fc6-85c6-3a8a9d672d6f","name":"Nettling Curse","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhenever enchanted creature attacks or blocks, its controller loses 3 life.\n{1}{R}: Enchanted creature attacks this turn if able.","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .expect("Nettling Curse compiles");

        let trigger = &compiled.abilities[1];
        assert!(matches!(
            &trigger.ast,
            AbilityAst::TriggeredEffects { trigger, effects, .. }
                if trigger.subject == crate::TriggerSubject::AttachedObject
                    && trigger.event == crate::TriggerEventKind::AttackersDeclared
                    && trigger.additional_events == [crate::TriggerEventKind::BecomesBlocking]
                    && effects.is_empty()
        ));
        assert!(matches!(
            trigger.program.operations.as_slice(),
            [
                Operation::Query { out: player, kind: QueryKind::Controller, inputs: host },
                Operation::ConstInt { out: amount, value: -3 },
                Operation::ProposeEvent { kind: ProposalKind::LifeChange, inputs },
                Operation::Return,
            ] if host == &trigger.program.parameters && inputs.as_slice() == [*player, *amount]
        ));

        let activated = &compiled.abilities[2];
        assert!(matches!(
            &activated.ast, AbilityAst::ActivatedEffects { effects, .. } if effects.is_empty()
        ));
        assert!(matches!(
            activated.program.operations.as_slice(),
            [
                Operation::Query { out: host, kind: QueryKind::AttachedObject, .. },
                Operation::AsTarget { out: target, input },
                Operation::ConstDuration { out: duration, value: DurationKind::UntilEndOfTurn },
                Operation::ConstCapturedRule { out: rule, value: CapturedRuleKind::AttackIfAble },
                Operation::ApplyAction { kind: ActionKind::CreateRuleEffect, inputs, item_bound: 1, .. },
                Operation::Return,
            ] if input == host && inputs.as_slice() == [*rule, *target, *duration]
        ));
        let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
            .expect("Nettling Curse draft evidence");
        let artifact = crate::compile_cardpack_artifact(source, &evidence)
            .expect("Nettling Curse cardpack artifact");
        crate::load_cardpack(&artifact).expect("Nettling Curse cardpack loads");
    }
}
