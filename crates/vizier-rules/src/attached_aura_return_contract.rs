use crate::{
    ActionContract, ActionSuspension, ActionVisibility, Capability, ProgramKind, ValueType,
};

pub(crate) const fn contract() -> ActionContract {
    ActionContract {
        inputs: &[ValueType::Object, ValueType::Int],
        required_capabilities: &[Capability::ZoneMoveProposal],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 3,
        per_item_work: 1,
    }
}

/// Which side of the attachment relationship the instruction returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachedAuraReturnKind {
    HostAndAllAurasToOwnerHands,
    SourceAuraToBattlefieldAttached,
}

impl AttachedAuraReturnKind {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::HostAndAllAurasToOwnerHands => 1,
            Self::SourceAuraToBattlefieldAttached => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::HostAndAllAurasToOwnerHands),
            2 => Some(Self::SourceAuraToBattlefieldAttached),
            _ => None,
        }
    }
}
