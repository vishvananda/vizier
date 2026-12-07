//! Magic's artifact error over the shared bounded codec.
pub(crate) use vizier_content_codec::{MAX_ARTIFACT_BYTES, MAX_SECTION_BYTES};

pub(crate) type Encoder = vizier_content_codec::Encoder<super::ArtifactError>;
pub(crate) type Decoder<'a> = vizier_content_codec::Decoder<'a, super::ArtifactError>;
