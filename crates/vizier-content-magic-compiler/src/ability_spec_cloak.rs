//! Typed source and subject axes for Magic's face-down procedures.
use super::ManifestSource;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloakSpec {
    Cards { source: ManifestSource, count: u16 },
    InspectedLibraryTop { look: u16, take: u16 },
    TargetAndLibrary { count: u16, tapped: bool },
    DisguiseSubset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceUpSubject {
    Source,
    Target,
}

impl super::EffectSpec {
    /// Preserve the ordinary face-up instruction when no target is named.
    #[must_use]
    pub const fn turn_source_face_up() -> Self {
        Self::TurnSourceFaceUp {
            subject: FaceUpSubject::Source,
        }
    }
}
