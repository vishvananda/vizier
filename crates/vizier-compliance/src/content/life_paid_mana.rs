use vizier_content_magic::{
    AbilityAst, EffectDuration, EffectSpec, LifePaidManaPermissionSpec, ManaKind,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::composed_spell;

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key != "create_life_paid_colorless_mana_permission" {
        return Ok(None);
    }
    if !operation.operands.is_empty() {
        return Err(ComplianceError::invalid(
            "local life-paid mana permission takes no operands",
        ));
    }
    Ok(Some(composed_spell(
        Vec::new(),
        vec![EffectSpec::CreateLifePaidManaPermission(
            LifePaidManaPermissionSpec {
                life_cost: 1,
                mana_kind: ManaKind::Colorless,
                mana_amount: 1,
                duration: EffectDuration::UntilEndOfTurn,
            },
        )],
        None,
    )))
}
