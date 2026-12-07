//! The unknown-tag error Magic's catalog codecs share with the program codec.
use super::ArtifactError;
use vizier_content_codec::CodecError;

pub(in crate::artifact) fn unknown(kind: &'static str, tag: u8) -> ArtifactError {
    CodecError::unknown_tag(kind, tag).into()
}
