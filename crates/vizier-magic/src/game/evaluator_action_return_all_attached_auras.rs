//! Typed attachment-return policy dispatch; unknown operand tags are refused.
use super::{CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile};
use vizier_rules::{ActionKind, AttachedAuraReturnKind};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let invalid = || EvaluationError::UnsupportedAction(ActionKind::AuraReturn);
    let [object, policy] = inputs else {
        return Err(invalid());
    };
    let object = super::object_value(registers, object.index)?.clone();
    let policy = AttachedAuraReturnKind::from_tag(super::int_value(registers, policy.index)?)
        .ok_or_else(invalid)?;
    let effect = match policy {
        AttachedAuraReturnKind::HostAndAllAurasToOwnerHands => {
            let crate::state::ObjectReference::Live(object) = object else {
                return Ok(());
            };
            CoreActionEffect::ReturnTargetAndAllAttachedAurasToOwnersHands {
                target: crate::state::TargetRef::Object(object),
            }
        }
        AttachedAuraReturnKind::SourceAuraToBattlefieldAttached => {
            CoreActionEffect::ReturnSourceAuraAttachedToObject { host: object }
        }
    };
    effects.push(ProgramEffect::CoreAction(effect));
    Ok(())
}
