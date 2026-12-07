//! Contract for detaching only the live source's outgoing attachments.
use vizier_engine::attachment::{AttachmentAccess, detach_source};
struct Access;
impl AttachmentAccess for Access {
    type Source = u32;
    type Relation = (u32, u32);
    type Removal = (u32, u32);
    fn source_is_live(&self, source: &u32) -> bool {
        *source < 4
    }
    fn attachments_from(&self, source: &u32) -> Vec<Self::Relation> {
        [(1, 2), (1, 3), (3, 1)]
            .into_iter()
            .filter(|(from, _)| from == source)
            .collect()
    }
    fn removal(&self, relation: Self::Relation) -> Self::Removal {
        relation
    }
}
/// Verify that source detachment preserves unrelated links and refuses stale incarnations.
///
/// # Panics
/// Panics when the shared attachment planner breaks its contract.
pub fn check_detachment() {
    assert_eq!(detach_source(&Access, &1), [(1, 2), (1, 3)]);
    assert_eq!(detach_source(&Access, &3), [(3, 1)]);
    assert!(detach_source(&Access, &2).is_empty());
    assert!(detach_source(&Access, &4).is_empty());
}
