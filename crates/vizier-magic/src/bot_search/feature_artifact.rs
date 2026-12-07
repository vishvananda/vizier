//! Pins for trained feature artifacts. Dense card-definition IDs and folded
//! token slots have meaning only with the pack and feature schema that made
//! them; composition features also depend on the format and legal pool.

use vizier_core::Hash256;

/// Increment when token families, bucket boundaries, slot folding, or other
/// feature semantics change. Adding a card under the same semantics changes
/// the cardpack pin, not this schema number.
pub const FEATURE_SCHEMA_VERSION: u32 = 2;

/// Context every corpus and fitted feature-weight file must name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureArtifactPins {
    pub schema: u32,
    pub cardpack: Hash256,
    pub format: Hash256,
    pub pool: Hash256,
}

impl FeatureArtifactPins {
    #[must_use]
    pub const fn new(cardpack: Hash256, format: Hash256, pool: Hash256) -> Self {
        Self {
            schema: FEATURE_SCHEMA_VERSION,
            cardpack,
            format,
            pool,
        }
    }
}

impl From<FeatureArtifactPins> for vizier_search::linear::FeatureArtifactPins {
    fn from(pins: FeatureArtifactPins) -> Self {
        let FeatureArtifactPins {
            schema,
            cardpack,
            format,
            pool,
        } = pins;
        Self {
            schema,
            cardpack,
            format,
            pool,
        }
    }
}
