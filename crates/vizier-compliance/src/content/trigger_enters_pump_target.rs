use crate::ComplianceError;
use vizier_content_magic::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    PermanentType, SourceTapCondition, StructuredAbility, TargetChooser, TargetSpec,
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_enters_pump_target_until_end_of_turn" {
        return Ok(None);
    }
    let [power, toughness] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "entry pump needs two signed changes",
        ));
    };
    let power = crate::content_support::integer_operand(power)?;
    let toughness = crate::content_support::integer_operand(toughness)?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: crate::content_support::ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: Some(AbilityZone::Battlefield),
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![TargetSpec {
                count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }],
            mode_choice: None,
            effects: vec![EffectSpec::Pump {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                recipient: EffectRecipient::Target,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
    }))
}
