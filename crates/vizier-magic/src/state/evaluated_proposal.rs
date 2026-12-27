//! Evaluated proposal operands shared by resolution and its saved groups.

use vizier_content_magic::TokenDefId;
use vizier_core::PlayerId;

use super::{ObjectLocation, ObjectReference, TargetRef};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedZoneMove {
    pub target: TargetRef,
    pub destination: ObjectLocation,
    pub controller: PlayerId,
    pub enters_tapped: bool,
}

impl EvaluatedZoneMove {
    /// An ordinary move delegates its arrival state to the battlefield rules.
    #[must_use]
    pub const fn ordinary(
        target: TargetRef,
        destination: ObjectLocation,
        controller: PlayerId,
    ) -> Self {
        Self {
            target,
            destination,
            controller,
            enters_tapped: false,
        }
    }
}

/// The tokens that one player creates in a batch (rule 608.2f). A batch holds
/// no attacker and no token with given colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvaluatedTokenCreation {
    pub definition: TokenDefId,
    /// The X of a token definition whose power or toughness is given when the
    /// token is created (111.3, 111.4).
    pub creation_x: Option<i64>,
    /// The toughness, where it is another number than `creation_x`.
    pub creation_toughness: Option<i64>,
    pub controller: PlayerId,
    pub count: u16,
    pub tapped: bool,
}

/// The token copies that one player creates in a batch (rule 608.2f). A batch
/// holds no attacker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluatedTokenCopy {
    pub copied: ObjectReference,
    pub definition: TokenDefId,
    pub controller: PlayerId,
    pub count: u16,
    pub tapped: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluatedProposal {
    CounterChange {
        target: TargetRef,
        counter_kind: i64,
        amount: i64,
    },
    CounterChangeBatch {
        changes: Vec<(TargetRef, i64, i64)>,
    },
    Damage {
        target: TargetRef,
        amount: i64,
    },
    DamageBatch {
        recipients: Vec<(TargetRef, i64)>,
    },
    Draw {
        player: PlayerId,
        count: i64,
    },
    LifeChange {
        player: PlayerId,
        amount: i64,
    },
    CreateToken(EvaluatedTokenCreation),
    CopyTokens(EvaluatedTokenCopy),
    ZoneMove(EvaluatedZoneMove),
    ZoneMoveBatch {
        moves: Vec<EvaluatedZoneMove>,
    },
    LoseGame(PlayerId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimultaneousProposalKind {
    Proposal(vizier_rules::ProposalKind),
    LoseGame,
}

impl EvaluatedProposal {
    /// Only scalar proposals and batched game losses can join a homogeneous batch.
    #[must_use]
    pub const fn simultaneous_kind(&self) -> Option<SimultaneousProposalKind> {
        match self {
            Self::CounterChange { .. } => Some(SimultaneousProposalKind::Proposal(
                vizier_rules::ProposalKind::CounterChange,
            )),
            Self::Damage { .. } => Some(SimultaneousProposalKind::Proposal(
                vizier_rules::ProposalKind::Damage,
            )),
            Self::ZoneMove(_) => Some(SimultaneousProposalKind::Proposal(
                vizier_rules::ProposalKind::ZoneMove,
            )),
            Self::LifeChange { .. } => Some(SimultaneousProposalKind::Proposal(
                vizier_rules::ProposalKind::LifeChange,
            )),
            Self::CreateToken(_) => Some(SimultaneousProposalKind::Proposal(
                vizier_rules::ProposalKind::CreateToken,
            )),
            Self::CopyTokens(_) => Some(SimultaneousProposalKind::Proposal(
                vizier_rules::ProposalKind::CreateTokenCopy,
            )),
            Self::LoseGame(_) => Some(SimultaneousProposalKind::LoseGame),
            Self::CounterChangeBatch { .. }
            | Self::DamageBatch { .. }
            | Self::Draw { .. }
            | Self::ZoneMoveBatch { .. } => None,
        }
    }
}
