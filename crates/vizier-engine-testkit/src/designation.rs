//! Shared insertion contract, independent of either game's status vocabulary.
use vizier_engine::designation_unique::{DesignationAccess, plan_remove, plan_unique};
use vizier_engine::ids::DesignationKindId;
struct Access {
    eligible: bool,
    records: Vec<DesignationKindId>,
}
impl DesignationAccess for Access {
    type Record = DesignationKindId;
    fn eligible(&self) -> bool {
        self.eligible
    }
    fn records(&self) -> &[Self::Record] {
        &self.records
    }
    fn kind(record: &Self::Record) -> DesignationKindId {
        *record
    }
    fn create(&self, kind: DesignationKindId) -> Self::Record {
        kind
    }
}
/// Check unique insertion and removal against the reference designation store.
///
/// # Panics
/// Panics if the shared procedures violate preservation, eligibility or idempotence.
pub fn assert_unique_insertion_contract() {
    let mut access = Access {
        eligible: true,
        records: vec![DesignationKindId(1)],
    };
    let after = plan_unique(&access, DesignationKindId(2)).unwrap();
    assert_eq!(after, vec![DesignationKindId(1), DesignationKindId(2)]);
    assert_eq!(access.records, vec![DesignationKindId(1)]);
    access.records = after;
    assert!(plan_unique(&access, DesignationKindId(2)).is_none());
    assert_eq!(
        plan_remove(&access, DesignationKindId(2)).unwrap(),
        vec![DesignationKindId(1)]
    );
    assert!(plan_remove(&access, DesignationKindId(3)).is_none());
    access.eligible = false;
    assert!(plan_remove(&access, DesignationKindId(2)).is_none());
    assert!(plan_unique(&access, DesignationKindId(3)).is_none());
}
