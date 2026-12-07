//! Evaluated proposal operands shared by resolution and its saved groups.

use vizier_core::PlayerId;

use super::{ObjectLocation, TargetRef};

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
    ZoneMove(EvaluatedZoneMove),
    ZoneMoveBatch {
        moves: Vec<EvaluatedZoneMove>,
    },
}

impl EvaluatedProposal {
    /// Only scalar proposals can be assembled into a homogeneous batch.
    #[must_use]
    pub const fn simultaneous_kind(&self) -> Option<vizier_rules::ProposalKind> {
        match self {
            Self::CounterChange { .. } => Some(vizier_rules::ProposalKind::CounterChange),
            Self::Damage { .. } => Some(vizier_rules::ProposalKind::Damage),
            Self::ZoneMove(_) => Some(vizier_rules::ProposalKind::ZoneMove),
            _ => None,
        }
    }
}
