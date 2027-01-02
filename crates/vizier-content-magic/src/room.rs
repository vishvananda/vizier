//! Typed door selection for Magic Room procedures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomDoor {
    Left,
    Right,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomUnlock {
    Door(RoomDoor),
    Both,
}
impl RoomUnlock {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Door(RoomDoor::Left) => 1,
            Self::Door(RoomDoor::Right) => 2,
            Self::Both => 3,
        }
    }
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Door(RoomDoor::Left)),
            2 => Some(Self::Door(RoomDoor::Right)),
            3 => Some(Self::Both),
            _ => None,
        }
    }
}

/// Added to a single door's tag, the door is locked or unlocked, whichever it
/// is not (rule 709.5).
pub const ROOM_TOGGLE_OFFSET: u8 = 3;

/// Rule-supplied unlock actions are identified by their typed source action.
#[must_use]
pub fn room_unlock_selection(
    catalog: &crate::DefinitionCatalog,
    definition: crate::AbilityDefId,
) -> Option<RoomUnlock> {
    let ability = catalog.ability(definition)?;
    if ability.activation.as_ref()?.timing != crate::ActivationTiming::Sorcery
        || !ability.targets.is_empty()
    {
        return None;
    }
    let program = catalog.program(ability.programs.resolution?)?;
    let [
        vizier_rules::Operation::ValidateTarget {
            target,
            target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
        },
        vizier_rules::Operation::ConstInt { out: mask, value },
        vizier_rules::Operation::ConstBool {
            out: change,
            value: true,
        },
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::RoomDoorChange,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        vizier_rules::Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [source, player] = program.parameters.as_slice() else {
        return None;
    };
    if source != target || inputs.as_slice() != [*source, *mask, *change, *player] {
        return None;
    }
    match u8::try_from(*value).ok().and_then(RoomUnlock::from_tag)? {
        selection @ RoomUnlock::Door(_) => Some(selection),
        RoomUnlock::Both => None,
    }
}
