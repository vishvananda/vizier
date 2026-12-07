use vizier_content_magic::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{spell_composed::targeted, target_subtype_operand};
use crate::ComplianceError;

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("aura_enchant_creature", []) => aura(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Creature,
        ])),
        ("aura_enchant_land", []) => aura(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Land,
        ])),
        ("aura_enchant_artifact", []) => aura(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Artifact,
        ])),
        ("aura_enchant_enchantment", []) => aura(TargetSpecPredicate::PermanentTypes(vec![
            PermanentType::Enchantment,
        ])),
        ("aura_enchant_subtype", [subtype]) => aura(TargetSpecPredicate::PermanentSubtype(
            target_subtype_operand(subtype)?,
        )),
        (key, _) if key.starts_with("aura_enchant_") => {
            return Err(ComplianceError::invalid(
                "local Aura enchant operation has invalid operands",
            ));
        }
        _ => return Ok(None),
    };
    Ok(Some(ast))
}

fn aura(predicate: TargetSpecPredicate) -> AbilityAst {
    targeted(predicate, vec![EffectSpec::AuraAttachment])
}
