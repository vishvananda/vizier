use std::fmt;

/// A malformed, oversized or unknown artifact encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    ArtifactTooLarge,
    SectionTooLarge(u16),
    Capacity,
    Truncated,
    TrailingBytes,
    InvalidBoolean,
    InvalidUtf8,
    LimitExceeded,
    InvalidMagic,
    UnsupportedArtifactVersion(u16),
    SectionHashMismatch(u16),
    UnknownTag { kind: &'static str, tag: u32 },
    InvalidReference,
}

impl CodecError {
    /// An unknown one-byte tag of the named kind.
    #[must_use]
    pub fn unknown_tag(kind: &'static str, tag: u8) -> Self {
        Self::UnknownTag {
            kind,
            tag: u32::from(tag),
        }
    }
}

impl fmt::Display for CodecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "artifact codec error: {self:?}")
    }
}

impl std::error::Error for CodecError {}
