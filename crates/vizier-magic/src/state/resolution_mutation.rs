//! Frozen, typed mutations retained while an entering object receives a choice.
use super::{DiscardCause, DrawInstruction, MagicEventKind, TargetRef, ZoneChangeRequest};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolutionMutation {
    ReturnTransformed {
        target: ObjectId,
        controller: PlayerId,
    },
    EnterAttacking {
        target: vizier_core::ObjectId,
        entry: AttackingEntry,
    },
    Events(Vec<MagicEventKind>),
    /// Knowledge events created by one explicit reveal proposal (rule 701.20a).
    RevealKnowledge(Vec<MagicEventKind>),
    Library(LibraryEdit),
    Reveal(vizier_core::ObjectId),
    MiracleReveal(vizier_core::ObjectId),
    Draw(DrawInstruction),
    RandomDiscard(RandomDiscardInstruction),
    ZoneChanges(Vec<ZoneChangeRequest>),
    ConditionalZoneMove(ConditionalZoneMovePlan),
    ReleaseLinkedExiles {
        source: vizier_core::ObjectId,
        actor: PlayerId,
    },
    ApplyMovedObjectEffects {
        target: vizier_core::ObjectId,
        continuous_effect: Option<crate::state::EffectId>,
        replacement_effect: Option<crate::state::EffectId>,
        ability: Option<vizier_content_magic::AbilityDefId>,
        source: crate::state::ObjectReference,
        controller: PlayerId,
        program: vizier_content_magic::ProgramId,
        counter_change: Option<(i64, i64)>,
        unearth: Option<vizier_content_magic::AbilityDefId>,
        suspect: bool,
        haste_effect: Option<crate::state::EffectId>,
        schedule_effect: Option<crate::state::EffectId>,
        keyword_until_next_turn: Option<(
            crate::state::EffectId,
            vizier_content_magic::KeywordAbilityId,
        )>,
    },
    CaptureTurnStart(PlayerId),
    CompleteOpeningRound,
}

/// Ordered operations on the same library, evaluated against its current state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryEdit {
    Shuffle(LibraryShuffle),
    Reorder(LibraryReorder),
}

impl LibraryEdit {
    #[must_use]
    pub fn shuffle(player: PlayerId) -> Self {
        Self::Shuffle(LibraryShuffle::whole(player))
    }
}

/// Move existing incarnations to a library edge in top-to-bottom order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryReorder {
    pub player: PlayerId,
    pub objects: Vec<ObjectId>,
    pub end: LibraryEnd,
    pub random: bool,
    pub deck: ReorderedDeck,
}

/// The deck of a player whose cards a reorder moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderedDeck {
    Library,
    /// The planar deck (rule 901.3). Its cards stay in the command zone.
    Planar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryEnd {
    Top,
    Bottom,
}

/// Shuffle one player's library while holding the indicated incarnations aside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryShuffle {
    pub player: PlayerId,
    pub excluded: Vec<ObjectId>,
}

impl LibraryShuffle {
    #[must_use]
    pub fn whole(player: PlayerId) -> Self {
        Self {
            player,
            excluded: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionalZoneMovePlan {
    Meld {
        requests: Vec<ZoneChangeRequest>,
        result: vizier_content_magic::CardDefId,
        controller: PlayerId,
        entry_designations: Vec<super::DesignationState>,
        attacking: Option<AttackingEntry>,
    },
    Single {
        request: ZoneChangeRequest,
        then: Vec<ConditionalZoneMoveFollowup>,
    },
    BatchWithDraws {
        requests: Vec<(ZoneChangeRequest, DrawInstruction)>,
    },
    AuraReanimation {
        request: Option<ZoneChangeRequest>,
        binding: AuraReanimationBinding,
    },
    AttachOnEntry {
        request: ZoneChangeRequest,
        host: TargetRef,
    },
    BatchWithControlLoss {
        requests: Vec<ZoneChangeRequest>,
        watcher: ArrivalControlLoss,
    },
    ConsultLibrary {
        player: PlayerId,
        name: vizier_content_magic::CardNameId,
        initial_exile: u64,
    },
    NoteLinkedExilePayment {
        note: Box<super::EffectState>,
        exile: Option<(ZoneChangeRequest, super::EffectId)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuraReanimationBinding {
    pub effect: super::EffectId,
    pub aura: ObjectId,
    pub controller: PlayerId,
    pub program: vizier_content_magic::ProgramId,
    pub departure: vizier_content_magic::AbilityDefId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivalControlLoss {
    pub effect: super::EffectId,
    pub source: super::ObjectReference,
    pub controller: PlayerId,
    pub program: vizier_content_magic::ProgramId,
    pub ability: vizier_content_magic::AbilityDefId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionalZoneMoveFollowup {
    ReturnTransformed {
        controller: PlayerId,
    },
    EnterAttacking(AttackingEntry),
    /// Enter attacking the player or planeswalker that the controller of
    /// the creature chooses as it enters (rule 508.4). The entry holds the
    /// first legal choice until the controller answers.
    EnterAttackingChosen(AttackingEntry),
    ZoneChanges(Vec<ZoneChangeRequest>),
    Draw(DrawInstruction),
    ReleaseLinkedExiles {
        source: vizier_core::ObjectId,
        actor: PlayerId,
    },
    ApplyMovedObjectEffects {
        continuous_effect: Option<crate::state::EffectId>,
        replacement_effect: Option<crate::state::EffectId>,
        ability: Option<vizier_content_magic::AbilityDefId>,
        source: crate::state::ObjectReference,
        controller: vizier_core::PlayerId,
        program: vizier_content_magic::ProgramId,
        counter_change: Option<(i64, i64)>,
        unearth: Option<vizier_content_magic::AbilityDefId>,
        suspect: bool,
        haste_effect: Option<crate::state::EffectId>,
        schedule_effect: Option<crate::state::EffectId>,
        keyword_until_next_turn: Option<(
            crate::state::EffectId,
            vizier_content_magic::KeywordAbilityId,
        )>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackingEntry {
    pub controller: PlayerId,
    pub defender: TargetRef,
    pub defending_player: PlayerId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RandomDiscardInstruction {
    pub player: PlayerId,
    pub count: i64,
    pub cause: DiscardCause,
    /// Cards selected for Library of Leng, in top-to-bottom order.
    pub library_top: Vec<ObjectId>,
    /// Selection fixed before a placement choice suspended this transaction.
    pub selection: Option<Box<crate::game::in_flight::RandomDiscardWitness>>,
}

impl RandomDiscardInstruction {
    /// Cards that a cost discards at random: nothing is selected yet.
    #[must_use]
    pub fn cost(player: PlayerId, count: u16) -> Self {
        Self {
            player,
            count: i64::from(count),
            cause: DiscardCause::Cost,
            library_top: Vec::new(),
            selection: None,
        }
    }
}
