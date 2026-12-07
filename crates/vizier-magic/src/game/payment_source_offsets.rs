//! Rebase a payer's provisional source snapshots when an earlier plan is inserted.
use super::super::mana::ManaPayment;
use crate::state::{LastKnownId, ObjectReference, RulesSource};

pub(super) fn prepend_snapshots(
    payment: &mut ManaPayment,
    first_provisional: usize,
    preceding: usize,
) -> Option<()> {
    let base = u32::try_from(first_provisional).ok()?;
    let offset = u32::try_from(preceding).ok()?;
    if offset == 0 {
        return Some(());
    }
    for entry in &mut payment.record.payments {
        if let RulesSource::Object(source) = &mut entry.source {
            rebase(source, base, offset)?;
        }
    }
    for unit in &mut payment.remaining {
        rebase(&mut unit.source, base, offset)?;
    }
    Some(())
}

fn rebase(source: &mut ObjectReference, base: u32, offset: u32) -> Option<()> {
    if let ObjectReference::LastKnown(id) = source
        && id.index() >= base
    {
        *id = LastKnownId::from_index(id.index().checked_add(offset)?);
    }
    Some(())
}
