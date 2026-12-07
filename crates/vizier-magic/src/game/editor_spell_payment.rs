//! Declared historical mana belongs to the authored root, not a live pool.
use super::PositionEditError;
use crate::state::{
    CostComponentId, GameInt, ManaKind, ManaRequirement, Payment, PaymentRecord, RuleTag,
    RulesSource,
};

/// Mana assumed to have been paid when constructing a position. It has no
/// claimed producing object, mana rider or spending permission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditorPaidMana {
    pub kind: ManaKind,
    pub amount: GameInt,
    pub snow: bool,
}

pub(super) fn record(
    mana: &[EditorPaidMana],
    requirements: &[ManaRequirement],
) -> Result<PaymentRecord, PositionEditError> {
    if mana.len() > 256 || requirements.len() > 256 {
        return Err(PositionEditError::Bounds);
    }
    if mana.iter().any(|unit| unit.amount <= GameInt::ZERO) {
        return Err(PositionEditError::InvalidSpellPayment);
    }
    let pool = mana
        .iter()
        .map(|unit| (unit.kind, unit.amount.get(), unit.snow))
        .collect::<Vec<_>>();
    let allocation = crate::game::mana::allocate_declared_mana(&pool, requirements)
        .ok_or(PositionEditError::InvalidSpellPayment)?;
    if allocation.unpaid.iter().any(|amount| *amount != 0) {
        return Err(PositionEditError::InvalidSpellPayment);
    }
    let mut payments = Vec::new();
    for (unit, declared) in mana.iter().enumerate() {
        let mut spent = GameInt::ZERO;
        for (requirement, allocated) in allocation.paid.iter().enumerate() {
            let amount = GameInt::from(allocated[unit]);
            spent = spent
                .checked_add(amount)
                .map_err(|_| PositionEditError::Bounds)?;
            if amount == GameInt::ZERO {
                continue;
            }
            payments.push(Payment {
                requirement: CostComponentId(
                    u32::try_from(requirement).map_err(|_| PositionEditError::Bounds)?,
                ),
                // CR 106 is generic mana provenance, not a fictional permanent
                // or mana-production event. Event zero denotes root context.
                source: RulesSource::Rule(RuleTag(106)),
                produced_by: vizier_core::EventSeq(0),
                amount,
                kind: declared.kind,
                snow: declared.snow,
                riders: Vec::new(),
                restrictions: Vec::new(),
            });
        }
        if spent != declared.amount {
            return Err(PositionEditError::InvalidSpellPayment);
        }
    }
    Ok(PaymentRecord { payments })
}
