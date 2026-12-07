use std::collections::{BTreeMap, BTreeSet};

use vizier_magic::state::CostComponentId;
use vizier_magic::{FloatingManaAssignment, PaymentSelection, VisibleManaPaymentDecision};
use vizier_protocol::vizier::mtg::v2 as wire;

use super::super::{WireError, WireErrorKind, bounded, required};

/// Bind cost components to the exact floating offers selected in a whole Pay.
/// The cast validates eligibility against its locked cost and spending rules.
///
/// # Errors
/// Rejects duplicate assignments and assignments to an unselected or nonfloating offer.
pub fn bind_payment_floating_assignments(
    payment: &VisibleManaPaymentDecision,
    selection: &mut PaymentSelection,
    offer_ids: &[u64],
    assignments: &[wire::PaymentFloatingAssignment],
) -> Result<(), WireError> {
    if assignments.is_empty() {
        return Ok(());
    }
    let field = "payment.floating_assignments";
    let invalid = || WireError::new(WireErrorKind::InvalidDomain, field);
    bounded(assignments.len(), field)?;
    let offers = payment
        .floating
        .iter()
        .map(|offer| (offer.id, offer.unit))
        .collect::<BTreeMap<_, _>>();
    let floating = offer_ids
        .iter()
        .filter_map(|id| Some((*id, *offers.get(id)?)))
        .collect::<Vec<_>>();
    if !floating
        .iter()
        .map(|(_, unit)| *unit)
        .eq(selection.floating.iter().copied())
    {
        return Err(invalid());
    }
    let picks = floating
        .iter()
        .enumerate()
        .map(|(pick, (id, _))| (*id, pick))
        .collect::<BTreeMap<_, _>>();
    if picks.len() != floating.len() {
        return Err(invalid());
    }
    let mut seen = BTreeSet::new();
    selection.floating_assignments = assignments
        .iter()
        .map(|assignment| {
            let offer_id = required(assignment.floating.as_ref(), field)?.value;
            if !seen.insert(offer_id) {
                return Err(invalid());
            }
            let pick = *picks.get(&offer_id).ok_or_else(invalid)?;
            Ok(FloatingManaAssignment {
                pick: u32::try_from(pick).map_err(|_| invalid())?,
                requirement: CostComponentId(assignment.requirement),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(())
}
