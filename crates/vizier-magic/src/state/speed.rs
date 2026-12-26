//! Player-owned speed and source-less rules abilities (CR 702.179).
use super::{ObjectReference, TriggerId, TurnId};
use vizier_content_magic::{AbilityDefId, ProgramId};
use vizier_core::{EventSeq, PlayerId};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlayerSpeed {
    pub value: u8,
    pub triggered_turn: Option<TurnId>,
}

impl PlayerSpeed {
    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.value <= 4 && (self.value != 0 || self.triggered_turn.is_none())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InherentAbilityKind {
    IncreaseSpeed,
    MonarchDraw,
    MonarchTransfer,
    TakeInitiative(PlayerId),
    VentureIntoUndercity,
    /// The inherent ability of rad counters (CR 728.1).
    Radiation,
    /// The planeswalking ability of a Planechase game (CR 901.8).
    Planeswalking,
}

impl InherentAbilityKind {
    #[must_use]
    pub const fn requires_subject(self) -> bool {
        match self {
            Self::IncreaseSpeed
            | Self::MonarchDraw
            | Self::TakeInitiative(_)
            | Self::VentureIntoUndercity
            | Self::Radiation
            | Self::Planeswalking => false,
            Self::MonarchTransfer => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InherentAbilityState {
    pub controller: PlayerId,
    pub trigger: TriggerId,
    pub kind: InherentAbilityKind,
    pub created_by: EventSeq,
    pub subject: Option<ObjectReference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingTriggerOrigin {
    Card {
        ability: AbilityDefId,
        program: ProgramId,
        source: ObjectReference,
    },
    Inherent(InherentAbilityKind),
}

impl PendingTriggerOrigin {
    #[must_use]
    pub const fn source(&self) -> Option<&ObjectReference> {
        match self {
            Self::Card { source, .. } => Some(source),
            Self::Inherent(_) => None,
        }
    }
    pub(crate) const fn source_mut(&mut self) -> Option<&mut ObjectReference> {
        match self {
            Self::Card { source, .. } => Some(source),
            Self::Inherent(_) => None,
        }
    }
}

pub(super) fn hash_speed<H: super::hash_key::StateHasher>(hash: &mut H, speed: PlayerSpeed) {
    hash.tag(speed.value);
    hash.bool(speed.triggered_turn.is_some());
    if let Some(turn) = speed.triggered_turn {
        hash.u64(turn.0);
    }
}
pub(super) fn hash_ability<H: super::hash_key::StateHasher>(
    hash: &mut H,
    ability: &InherentAbilityState,
) {
    hash.u32(ability.controller.0);
    hash.sequence(super::hash_key::SequenceClass::Trigger, ability.trigger.0);
    match ability.kind {
        InherentAbilityKind::IncreaseSpeed => hash.tag(1),
        InherentAbilityKind::MonarchDraw => hash.tag(2),
        InherentAbilityKind::MonarchTransfer => {
            hash.tag(3);
            if let Some(subject) = &ability.subject {
                super::hash_entity::hash_object_reference(hash, subject);
            }
        }
        InherentAbilityKind::TakeInitiative(player) => {
            hash.tag(4);
            hash.u32(player.0);
        }
        InherentAbilityKind::VentureIntoUndercity => hash.tag(5),
        InherentAbilityKind::Radiation => hash.tag(6),
        InherentAbilityKind::Planeswalking => hash.tag(86),
    }
    hash.event(ability.created_by);
}
pub(super) fn hash_origin<H: super::hash_key::StateHasher>(
    hash: &mut H,
    origin: &PendingTriggerOrigin,
) {
    match origin {
        PendingTriggerOrigin::Card {
            ability,
            program,
            source,
        } => {
            hash.tag(1);
            hash.u32(ability.index());
            hash.u32(program.index());
            super::hash_entity::hash_object_reference(hash, source);
        }
        PendingTriggerOrigin::Inherent(InherentAbilityKind::IncreaseSpeed) => hash.tag(2),
        PendingTriggerOrigin::Inherent(InherentAbilityKind::MonarchDraw) => hash.tag(3),
        PendingTriggerOrigin::Inherent(InherentAbilityKind::MonarchTransfer) => hash.tag(4),
        PendingTriggerOrigin::Inherent(InherentAbilityKind::TakeInitiative(player)) => {
            hash.tag(5);
            hash.u32(player.0);
        }
        PendingTriggerOrigin::Inherent(InherentAbilityKind::VentureIntoUndercity) => hash.tag(6),
        PendingTriggerOrigin::Inherent(InherentAbilityKind::Radiation) => hash.tag(7),
        PendingTriggerOrigin::Inherent(InherentAbilityKind::Planeswalking) => hash.tag(87),
    }
}

pub(super) fn remove_ability(
    state: &mut super::MagicState,
    object: &super::ObjectState,
) -> Result<(), super::EventApplyError> {
    if !matches!(object.role, super::ObjectRole::InherentAbility(_))
        || state.objects().get(object.id) != Some(object)
    {
        return Err(super::EventApplyError::Precondition);
    }
    super::remove_membership(state, object).map_err(super::EventApplyError::Zone)?;
    state
        .objects_mut()
        .remove(object.id)
        .map_err(|_| super::EventApplyError::Arena)?;
    Ok(())
}
