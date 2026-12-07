use vizier_content_magic::ArtifactError;
use vizier_magic::CardPackError;

pub(super) fn unsupported_pack_version(error: &CardPackError) -> bool {
    matches!(
        error,
        CardPackError::Artifact(ArtifactError::UnsupportedArtifactVersion(_))
    )
}
