use crate::{AbilityAst, AbilityZone, PermanentType, TriggerControllerScope, TriggerEventKind};

pub(crate) fn targeted_discard(count: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast_with_targets(
            crate::TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                step: None,
                source_tap_condition: crate::SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: Some(AbilityZone::Battlefield),
                to_zone: Some(AbilityZone::Graveyard),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: crate::TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![crate::ability_spec::one(crate::TargetSpecPredicate::Player)],
            vec![crate::EffectSpec::Primitive(
                crate::EffectPrimitive::ChosenDiscard {
                    count: crate::NumberExpr::Constant(count),
                    player: crate::EffectRecipient::Target,
                    chooser: crate::EffectRecipient::Target,
                },
            )],
        ),
        "trigger.attached_creature_dies_targeted_discard",
        "discard.targeted_chosen",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectPrimitive, NumberExpr, PermanentType, TriggerEventKind};

    pub(crate) fn enchanted_creature_death_targets_a_player_to_discard_two() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "When enchanted creature dies, target player discards two cards.",
        );
        let syntax = &ability.syntax_form;
        let mechanic = &ability.mechanic_id;
        let ast = ability.ast;
        let AbilityAst::TriggeredEffects {
            trigger,
            targets,
            effects,
            ..
        } = ast
        else {
            panic!("triggered ability");
        };
        assert_eq!(syntax, "trigger.attached_creature_dies_targeted_discard");
        assert_eq!(mechanic, "discard.targeted_chosen");
        assert_eq!(trigger.event, TriggerEventKind::ZoneChange);
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))
        );
        assert!(matches!(
            targets.as_slice(),
            [crate::TargetSpec {
                predicate: crate::TargetSpecPredicate::Player,
                ..
            }]
        ));
        assert!(matches!(
            effects.as_slice(),
            [crate::EffectSpec::Primitive(
                EffectPrimitive::ChosenDiscard {
                    count: NumberExpr::Constant(2),
                    player: crate::EffectRecipient::Target,
                    chooser: crate::EffectRecipient::Target,
                }
            )]
        ));
    }
}
