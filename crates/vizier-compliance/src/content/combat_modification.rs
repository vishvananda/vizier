use vizier_content_magic::{
    AbilityAst, CardCastingRestriction, EffectCondition, EffectDuration, EffectRecipient,
    EffectSpec, GrantedKeyword, PermanentType, ScheduleBoundaryKind, SpellEffectSpec, TargetSpec,
    TargetSpecPredicate,
};

pub(super) fn structured() -> AbilityAst {
    AbilityAst::SpellEffects(SpellEffectSpec {
        additional_costs: Vec::new(),
        variable_mana_requirement: None,
        variable_maximum: None,
        variable_definition: None,
        target_count_cost_increase: None,
        mode_choice: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_payment: None,
        targets: vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }],
        effects: vec![
            EffectSpec::PumpPowerByTargetPower {
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Trample,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::ScheduleEffect {
                boundary: ScheduleBoundaryKind::any(vizier_content_magic::ScheduleStep::End),
                unless_paid: None,
                effect: vizier_content_magic::ScheduledPayload::CapturedObject {
                    subject: vizier_content_magic::EffectRecipient::Target,
                    action: vizier_content_magic::ScheduledObjectAction::Destroy {
                        condition: Some(EffectCondition::ObjectAttackedThisTurn),
                    },
                },
            },
        ],
        duration: Some(EffectDuration::UntilEndOfTurn),
        casting_restriction: Some(CardCastingRestriction::BeforeCombatDamage),
    })
}
