use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationErrorKind {
    ActionContinuationMismatch,
    ActionProgramKindMismatch,
    ArityMismatch,
    CapabilityMismatch,
    CaptureTimeMismatch,
    ContributionProgramKindMismatch,
    DuplicateCapture,
    DuplicateContinuation,
    DuplicateNativeOperation,
    IncompleteNativeContract,
    InvalidCollectionBound,
    InvalidIterationAuthority,
    InvalidSimultaneousOperation,
    InvalidSemanticValue,
    IterationItemType,
    MissingTerminator,
    NativeCodecMismatch,
    NativeOutputMismatch,
    NativeProgramKindMismatch,
    OperationAfterTerminator,
    OperationDepthExceeded,
    OutputTypeMismatch,
    ProposalNotAllowed,
    RegionOwnerMismatch,
    RegisterRedefined,
    RegisterTypeMismatch,
    RestrictionProgramKindMismatch,
    ReplacementOutsideReplacementProgram,
    UninitializedRegister,
    UnknownCapture,
    UnknownNativeOperation,
    UnsupportedContinuationVersion,
    UnsupportedIrVersion,
    WorkOverflow,
}

impl VerificationErrorKind {
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ActionContinuationMismatch => "action_continuation_mismatch",
            Self::ActionProgramKindMismatch => "action_program_kind_mismatch",
            Self::ArityMismatch => "arity_mismatch",
            Self::CapabilityMismatch => "capability_mismatch",
            Self::CaptureTimeMismatch => "capture_time_mismatch",
            Self::ContributionProgramKindMismatch => "contribution_program_kind_mismatch",
            Self::DuplicateCapture => "duplicate_capture",
            Self::DuplicateContinuation => "duplicate_continuation",
            Self::DuplicateNativeOperation => "duplicate_native_operation",
            Self::IncompleteNativeContract => "incomplete_native_contract",
            Self::InvalidCollectionBound => "invalid_collection_bound",
            Self::InvalidIterationAuthority => "invalid_iteration_authority",
            Self::InvalidSimultaneousOperation => "invalid_simultaneous_operation",
            Self::InvalidSemanticValue => "invalid_semantic_value",
            Self::IterationItemType => "iteration_item_type",
            Self::MissingTerminator => "missing_terminator",
            Self::NativeCodecMismatch => "native_codec_mismatch",
            Self::NativeOutputMismatch => "native_output_mismatch",
            Self::NativeProgramKindMismatch => "native_program_kind_mismatch",
            Self::OperationAfterTerminator => "operation_after_terminator",
            Self::OperationDepthExceeded => "operation_depth_exceeded",
            Self::OutputTypeMismatch => "output_type_mismatch",
            Self::ProposalNotAllowed => "proposal_not_allowed",
            Self::RegionOwnerMismatch => "region_owner_mismatch",
            Self::RegisterRedefined => "register_redefined",
            Self::RegisterTypeMismatch => "register_type_mismatch",
            Self::RestrictionProgramKindMismatch => "restriction_program_kind_mismatch",
            Self::ReplacementOutsideReplacementProgram => "replacement_outside_replacement_program",
            Self::UninitializedRegister => "uninitialized_register",
            Self::UnknownCapture => "unknown_capture",
            Self::UnknownNativeOperation => "unknown_native_operation",
            Self::UnsupportedContinuationVersion => "unsupported_continuation_version",
            Self::UnsupportedIrVersion => "unsupported_ir_version",
            Self::WorkOverflow => "work_overflow",
        }
    }
}

impl fmt::Display for VerificationErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for VerificationErrorKind {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationError {
    pub kind: VerificationErrorKind,
    pub detail: String,
}

impl VerificationError {
    pub(super) fn new(kind: VerificationErrorKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }

    #[must_use]
    pub const fn code(&self) -> &'static str {
        self.kind.code()
    }
}

impl fmt::Display for VerificationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for VerificationError {}
