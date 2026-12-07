use vizier_content_magic::{
    EffectRecipient, EffectSpec, ScheduleBoundaryKind, StructuredAbility, TargetSpecPredicate,
    TriggerEffect, TriggerPlayer, TriggerSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::super::{ability_ordinal, positive_i64_operand, positive_u32_operand};
use crate::ComplianceError;

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ("damage_player_delayed_life_loss_unless_paid", [loss, cost]) = (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) else {
        return Ok(None);
    };
    let loss = positive_i64_operand(loss, "local delayed life loss")?;
    let cost = positive_u32_operand(cost, "local delayed cancellation cost")?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: super::damage_trigger_ast(
            TriggerSubject::Source,
            Some(TargetSpecPredicate::Player),
            EffectSpec::ScheduleEffect {
                boundary: ScheduleBoundaryKind::controller(
                    vizier_content_magic::ScheduleStep::Draw,
                ),
                unless_paid: Some((EffectRecipient::TriggerEventPlayer, cost)),
                effect: vizier_content_magic::ScheduledPayload::Resolve(Box::new(
                    EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::LoseLife {
                            player: TriggerPlayer::AbilityController,
                            amount: loss,
                        },
                    },
                )),
            },
        ),
    }))
}
