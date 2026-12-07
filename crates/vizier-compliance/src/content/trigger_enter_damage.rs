use super::{ability_ordinal, positive_i64_operand, rule_key_operand};
use crate::ComplianceError;
use vizier_content_magic::{
    AbilityAst, EffectRecipient, EffectSpec, NumberExpr, PermanentType, StructuredAbility,
    TargetChooser, TargetSpec, TargetSpecPredicate, TriggerEffect, TriggerPlayer,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "source_entry_damage" {
        return Ok(None);
    }
    let [recipient, amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "entry damage needs recipient and amount",
        ));
    };
    let amount = positive_i64_operand(amount, "entry damage amount")?;
    let (targets, effect) = match rule_key_operand(recipient) {
        Some("target") => (
            vec![one(TargetSpecPredicate::Any)],
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
        ),
        Some("target_creature") => (
            vec![one(TargetSpecPredicate::PermanentTypes(vec![
                PermanentType::Creature,
            ]))],
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
        ),
        Some("target_player_or_planeswalker") => (
            vec![one(TargetSpecPredicate::PlayerOrPlaneswalker)],
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
        ),
        Some("target_opponent") => (
            vec![one(TargetSpecPredicate::OpponentPlayer)],
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
        ),
        Some("source_controller") => (
            Vec::new(),
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::AbilityController,
                    amount,
                },
            },
        ),
        Some("each_opponent") => (
            Vec::new(),
            EffectSpec::OpponentDamage {
                amount: NumberExpr::Constant(amount),
            },
        ),
        _ => {
            return Err(ComplianceError::invalid(
                "unsupported entry damage recipient",
            ));
        }
    };
    let mut ast = super::builders::source_entry_trigger_ast(None, vec![effect]);
    if let AbilityAst::TriggeredEffects {
        targets: selected,
        trigger,
        ..
    } = &mut ast
    {
        *selected = targets;
        trigger.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ]));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}

fn one(predicate: TargetSpecPredicate) -> TargetSpec {
    TargetSpec {
        count_binding: vizier_content_magic::TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate,
        distinct: true,
        chooser: TargetChooser::AbilityController,
    }
}
