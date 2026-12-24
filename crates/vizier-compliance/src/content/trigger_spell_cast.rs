use vizier_content_magic::{
    AbilityAst, CounterChangeAmount, CounterKind, EffectRecipient, EffectSpec, SourceTapCondition,
    StructuredAbility, TargetSpecPredicate, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{color_operand, permanent_type_operand};
use crate::ComplianceError;
use crate::content_support::{
    ability_ordinal, integer_operand, positive_i64_operand, positive_u32_operand, rule_key_operand,
};

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    match operation.operation_key.as_str() {
        "spell_cast_controller_may_pay_gain_life" => payment(index, operation).map(Some),
        "spell_cast_controller_may_draw" => optional_draw(index, operation).map(Some),
        "spell_cast_change_source_counters" => source_counters(index, operation).map(Some),
        _ => Ok(None),
    }
}

fn payment(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [filter, amount, cost @ ..] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local spell-cast payment requires a filter, life, and mana operands",
        ));
    };
    ability(
        index,
        spell_filter(filter)?,
        TriggerControllerScope::Any,
        Some(vizier_content_magic::ResolutionPaymentSpec {
            cost: vizier_content_magic::ResolutionPaymentCostSpec::Fixed(
                super::trigger::mana_cost::fixed_mana_cost(cost)?,
            ),
            payer: TriggerPlayer::AbilityController,
            effect_on: vizier_content_magic::ResolutionPaymentOutcome::Paid,
            repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }),
        EffectSpec::TriggerPlayerChange {
            effect: TriggerEffect::GainLife {
                player: TriggerPlayer::AbilityController,
                amount: positive_i64_operand(amount, "local trigger life amount")?,
            },
        },
    )
}

fn optional_draw(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [card_type, count] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local spell-cast optional draw requires card type and count",
        ));
    };
    let card_type = permanent_type_operand(card_type)?;
    if card_type != vizier_content_magic::PermanentType::Enchantment {
        return Err(ComplianceError::unsupported(
            "local spell-cast optional draw supports enchantment spells",
        ));
    }
    ability(
        index,
        TargetSpecPredicate::SpellType(card_type),
        TriggerControllerScope::SourceController,
        None,
        EffectSpec::OptionalDraw {
            count: positive_u32_operand(count, "local optional draw count")?,
            recipient: EffectRecipient::AbilityController,
        },
    )
}

fn source_counters(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [filter, scope, counter, amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local spell-cast counter trigger requires filter, scope, counter, and amount",
        ));
    };
    let scope = match rule_key_operand(scope) {
        Some("any") => TriggerControllerScope::Any,
        Some("source_controller") => TriggerControllerScope::SourceController,
        Some("opponent_of_source_controller") => TriggerControllerScope::OpponentOfSourceController,
        _ => {
            return Err(ComplianceError::unsupported(
                "local spell-cast controller scope is unsupported",
            ));
        }
    };
    let counter = match rule_key_operand(counter) {
        Some("plus_one_plus_one") => CounterKind::PlusOnePlusOne,
        Some("plus_one_plus_zero") => CounterKind::PlusOnePlusZero,
        _ => {
            return Err(ComplianceError::unsupported(
                "local spell-cast source counter is unsupported",
            ));
        }
    };
    ability(
        index,
        spell_filter(filter)?,
        scope,
        None,
        EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(counter),
                amount: CounterChangeAmount::Fixed(integer_operand(amount)?),
                recipient: EffectRecipient::Source,
            },
        ),
    )
}

fn spell_filter(value: &proto::Value) -> Result<TargetSpecPredicate, ComplianceError> {
    match value.kind.as_ref() {
        Some(proto::value::Kind::Color(_)) => {
            Ok(TargetSpecPredicate::spell_color(color_operand(value)?))
        }
        Some(proto::value::Kind::CardType(_)) => Ok(TargetSpecPredicate::SpellType(
            permanent_type_operand(value)?,
        )),
        _ => Err(ComplianceError::invalid(
            "local spell-cast filter must be a color or card type",
        )),
    }
}

fn ability(
    index: usize,
    object_filter: TargetSpecPredicate,
    controller_scope: TriggerControllerScope,
    resolution_payment: Option<vizier_content_magic::ResolutionPaymentSpec>,
    effect: EffectSpec,
) -> Result<StructuredAbility, ComplianceError> {
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::SpellCast,
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: Some(object_filter),
                controller_scope,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment,
                resolution_sacrifice: None,
            }),
            active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: None,
        },
    })
}
