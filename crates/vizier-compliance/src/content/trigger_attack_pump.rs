//! Case-language authoring for the existing source attack pump.
use crate::ComplianceError;
use vizier_content_magic::{
    AbilityAst, AbilityZone, EffectDuration, EffectRecipient, EffectSpec, NumberExpr,
    SourceTapCondition, StructuredAbility, TriggerControllerScope, TriggerEventKind, TriggerSpec,
    TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let (event, additional_events) = match operation.operation_key.as_str() {
        "source_attacks_self_pump_until_end_of_turn" => {
            (TriggerEventKind::AttackersDeclared, Vec::new())
        }
        "source_combat_block_self_pump_until_end_of_turn" => (
            TriggerEventKind::BecomesBlocking,
            vec![TriggerEventKind::BecomesBlocked],
        ),
        _ => return Ok(None),
    };
    let [power, toughness] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "attack pump needs two signed changes",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: crate::content_support::ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event,
                additional_events,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Source,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Pump {
                power: NumberExpr::Constant(crate::content_support::integer_operand(power)?),
                toughness: NumberExpr::Constant(crate::content_support::integer_operand(
                    toughness,
                )?),
                recipient: EffectRecipient::Source,
            }],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
    }))
}
