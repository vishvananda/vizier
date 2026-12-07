//! Source-relative detachment plans; the game owns identity and event vocabulary.

pub trait AttachmentAccess {
    type Source;
    type Relation;
    type Removal;

    /// Only the original live incarnation may detach its relationships.
    fn source_is_live(&self, source: &Self::Source) -> bool;
    fn attachments_from(&self, source: &Self::Source) -> Vec<Self::Relation>;
    fn removal(&self, relation: Self::Relation) -> Self::Removal;
}

/// Plan removal of the live source's outgoing attachments only. No mutation is
/// performed: the game's normal transaction reducer admits these proposals.
pub fn detach_source<A: AttachmentAccess>(access: &A, source: &A::Source) -> Vec<A::Removal> {
    if !access.source_is_live(source) {
        return Vec::new();
    }
    access
        .attachments_from(source)
        .into_iter()
        .map(|relation| access.removal(relation))
        .collect()
}
