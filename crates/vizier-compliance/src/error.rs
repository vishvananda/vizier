use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComplianceErrorKind {
    /// The recipient boundary refused a representable action as illegal.
    RecipientRejected,
    Invalid,
    Unsupported,
    EngineFault,
    Io,
}

#[derive(Debug)]
pub struct ComplianceError {
    kind: ComplianceErrorKind,
    message: String,
    source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl ComplianceError {
    #[must_use]
    pub fn recipient_rejected(message: impl Into<String>) -> Self {
        Self::new(ComplianceErrorKind::RecipientRejected, message)
    }

    #[must_use]
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ComplianceErrorKind::Invalid, message)
    }

    #[must_use]
    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(ComplianceErrorKind::Unsupported, message)
    }

    #[must_use]
    pub fn fault(message: impl Into<String>) -> Self {
        Self::new(ComplianceErrorKind::EngineFault, message)
    }

    #[must_use]
    pub fn io(message: impl Into<String>, source: std::io::Error) -> Self {
        Self {
            kind: ComplianceErrorKind::Io,
            message: message.into(),
            source: Some(Box::new(source)),
        }
    }

    #[must_use]
    pub const fn kind(&self) -> ComplianceErrorKind {
        self.kind
    }

    fn new(kind: ComplianceErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            source: None,
        }
    }
}

impl fmt::Display for ComplianceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ComplianceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|error| error as &(dyn std::error::Error + 'static))
    }
}
