//! Idempotent designation insertion; games supply eligibility and record construction.
use crate::ids::DesignationKindId;

pub trait DesignationAccess {
    type Record: Clone;
    fn eligible(&self) -> bool;
    fn records(&self) -> &[Self::Record];
    fn kind(record: &Self::Record) -> DesignationKindId;
    fn create(&self, kind: DesignationKindId) -> Self::Record;
}

/// Plan one insertion without mutating state. An ineligible subject or an
/// existing designation of this kind produces no event, including no new ID.
#[must_use]
pub fn plan_unique<A: DesignationAccess>(
    access: &A,
    kind: DesignationKindId,
) -> Option<Vec<A::Record>> {
    if !access.eligible()
        || access
            .records()
            .iter()
            .any(|record| A::kind(record) == kind)
    {
        return None;
    }
    let mut after = access.records().to_vec();
    after.push(access.create(kind));
    Some(after)
}

/// Plan removal of a designation kind, preserving all other stored records.
/// No record is constructed and an absent or ineligible designation is a no-op.
#[must_use]
pub fn plan_remove<A: DesignationAccess>(
    access: &A,
    kind: DesignationKindId,
) -> Option<Vec<A::Record>> {
    if !access.eligible()
        || !access
            .records()
            .iter()
            .any(|record| A::kind(record) == kind)
    {
        return None;
    }
    Some(
        access
            .records()
            .iter()
            .filter(|record| A::kind(record) != kind)
            .cloned()
            .collect(),
    )
}
