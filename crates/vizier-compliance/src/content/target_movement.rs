//! Local DSL movement constructs the same shared primitive as Oracle lowering.
use vizier_content_magic::{AbilityAst, AbilityZone, EffectSpec, TargetSpecPredicate};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{
    permanent_type_operands, rule_key_operand, targeted_spell, zone_move_destination_operand,
};
use crate::ComplianceError;

pub(super) fn graveyard_move_spell_ast(
    destination: &proto::Value,
    selector: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let card_types = if selector.len() == 1 && rule_key_operand(&selector[0]) == Some("any_card") {
        Vec::new()
    } else {
        permanent_type_operands(selector)?
    };
    Ok(targeted_spell(
        TargetSpecPredicate::SourceControllerZoneCards {
            zone: AbilityZone::Graveyard,
            card_types,
        },
        vec![EffectSpec::Primitive(
            vizier_content_magic::EffectPrimitive::MoveTarget(
                zone_move_destination_operand(destination)?.into(),
            ),
        )],
    ))
}
