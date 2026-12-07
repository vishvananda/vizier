use super::{ability_ordinal, positive_i64_operand, rule_key_operand};
use crate::ComplianceError;
use vizier_content_magic::{
    AbilityAst, AbilityZone, EffectRecipient, EffectSpec, NumberExpr, PermanentType,
    SourceTapCondition, StructuredAbility, TargetChooser, TargetSpec, TargetSpecPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSpec,
    TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "opponent_damage_trigger" {
        return Ok(None);
    }
    let [source, amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "opponent damage trigger needs source and amount",
        ));
    };
    let (event, observation_condition, object_filter, controller_scope, exclude_source, to_zone) =
        match rule_key_operand(source) {
            Some("other_creature_you_control_enters") => (
                TriggerEventKind::ZoneChange,
                None,
                Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
                TriggerControllerScope::SourceController,
                true,
                Some(AbilityZone::Battlefield),
            ),
            Some("other_villain_or_artifact_you_control_enters") => (
                TriggerEventKind::ZoneChange,
                None,
                Some(TargetSpecPredicate::PermanentTypesOrSubtypes {
                    card_types: vec![PermanentType::Artifact],
                    subtypes: vec!["Villain".to_owned()],
                }),
                TriggerControllerScope::SourceController,
                true,
                Some(AbilityZone::Battlefield),
            ),
            Some("player_second_spell") => (
                TriggerEventKind::SpellCast,
                Some(TriggerObservationCondition::SpellCastOrdinal(2)),
                None,
                TriggerControllerScope::Any,
                false,
                None,
            ),
            _ => {
                return Err(ComplianceError::invalid(
                    "unsupported opponent damage source",
                ));
            }
        };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition,
                intervening_condition: None,
                from_zone: None,
                to_zone,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter,
                controller_scope,
                exclude_source,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: vec![TargetSpec {
                count_binding: vizier_content_magic::TargetCountBinding::Fixed,
                minimum: 1,
                maximum: 1,
                predicate: TargetSpecPredicate::OpponentPlayer,
                distinct: true,
                chooser: TargetChooser::AbilityController,
            }],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(positive_i64_operand(
                        amount,
                        "opponent damage amount",
                    )?),
                    recipient: EffectRecipient::Target,
                },
            )],
            duration: None,
        },
    }))
}
