use vizier_content_magic::EffectPrimitive;
use vizier_content_magic::{
    AbilityAst, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageSourceSpec, EffectRecipient, EffectSpec, ManaCostExpr, ManaSymbol, NumberExpr,
    PreventedDamageKind, PreventionPaymentSpec, TargetSpecPredicate,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::{
    composed_activated, composed_activation, composed_spell, number_expr_operand, one_target,
    positive_i64_operand, positive_u32_operand,
};

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key == "prevent_all_combat_damage" {
        if !operation.operands.is_empty() {
            return Err(ComplianceError::invalid(
                "local combat-damage prevention takes no operands",
            ));
        }
        return Ok(Some(composed_spell(
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::All,
                source: DamageSourceSpec::Any,
                kind: PreventedDamageKind::Combat,
                rider: DamagePreventionRider::None,
            })],
            None,
        )));
    }
    if operation.operation_key == "prevent_next_damage_from_chosen_source_and_gain_life" {
        if !operation.operands.is_empty() {
            return Err(ComplianceError::invalid(
                "local chosen-source prevention with life gain takes no operands",
            ));
        }
        return Ok(Some(composed_spell(
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
                amount: DamagePreventionAmount::All,
                subject: DamagePreventionSubject::Recipient(EffectRecipient::AbilityController),
                source: DamageSourceSpec::Chosen { color: None },
                kind: PreventedDamageKind::Any,
                rider: DamagePreventionRider::GainLifeEqualToPrevented,
            })],
            None,
        )));
    }
    if operation.operation_key != "targeted_prevention_with_repeatable_payment" {
        return Ok(None);
    }
    let [initial, payment, additional] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local repeatable prevention requires initial, payment, and additional amounts",
        ));
    };
    let initial = number_expr_operand(initial)?;
    if matches!(initial, NumberExpr::Constant(value) if value < 0) {
        return Err(ComplianceError::invalid(
            "local initial prevention amount cannot be negative",
        ));
    }
    Ok(Some(composed_spell(
        vec![one_target(TargetSpecPredicate::Any)],
        vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::Next(initial),
            subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
            source: DamageSourceSpec::Any,
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::RepeatablePayment(PreventionPaymentSpec {
                mana_cost: ManaCostExpr {
                    symbols: vec![ManaSymbol::Generic(positive_u32_operand(
                        payment,
                        "local prevention payment",
                    )?)],
                },
                amount: positive_i64_operand(additional, "local additional prevention amount")?,
            }),
        })],
        None,
    )))
}

pub(super) fn activated(
    mana_cost: ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let [recipient, amount] = operands else {
        return Err(ComplianceError::invalid(
            "local activated prevention requires a recipient and amount",
        ));
    };
    let amount = positive_i64_operand(amount, "local activated prevention amount")?;
    match crate::content_support::rule_key_operand(recipient) {
        Some("ability_controller") => Ok(fixed_activated_prevention(
            mana_cost,
            taps_source,
            amount,
            EffectRecipient::AbilityController,
        )),
        Some("target") => Ok(fixed_activated_prevention(
            mana_cost,
            taps_source,
            amount,
            EffectRecipient::Target,
        )),
        Some("source") => Ok(fixed_activated_prevention(
            mana_cost,
            taps_source,
            amount,
            EffectRecipient::Source,
        )),
        _ => Err(ComplianceError::invalid(
            "local activated prevention requires source, target, or ability_controller",
        )),
    }
}

fn fixed_activated_prevention(
    mana_cost: ManaCostExpr,
    taps_source: bool,
    amount: i64,
    recipient: EffectRecipient,
) -> AbilityAst {
    let targets = if recipient == EffectRecipient::Target {
        vec![one_target(TargetSpecPredicate::Any)]
    } else {
        Vec::new()
    };
    composed_activated(
        composed_activation(mana_cost, taps_source),
        targets,
        vec![EffectSpec::Primitive(EffectPrimitive::PreventDamage {
            amount: DamagePreventionAmount::Next(NumberExpr::Constant(amount)),
            subject: DamagePreventionSubject::Recipient(recipient),
            source: DamageSourceSpec::Any,
            kind: PreventedDamageKind::Any,
            rider: DamagePreventionRider::None,
        })],
        None,
    )
}
