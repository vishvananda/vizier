//! Canonical identity of the compiled semantic vocabulary.

use vizier_core::CanonicalHasher;
use vizier_rules::SemanticNamespace;

/// Hashes a version-one semantic vocabulary declaration at its content boundary.
#[must_use]
pub fn semantic_descriptor_hash(
    namespace: SemanticNamespace,
    external_id: &str,
) -> vizier_core::Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-semantic-descriptor-v1");
    hash.tag(match namespace {
        SemanticNamespace::Supertype => 1,
        SemanticNamespace::CardType => 2,
        SemanticNamespace::Subtype => 3,
        SemanticNamespace::KeywordAbility => 4,
        SemanticNamespace::Mechanic => 5,
        SemanticNamespace::CardName => 6,
    });
    hash.bytes(external_id.as_bytes());
    hash.u32(1);
    hash.finish()
}
