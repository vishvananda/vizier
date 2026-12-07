//! Door actions are decoded from the typed selection, never from a card identity.
use super::{
    decode::ProgramDecoder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, RoomUnlock};
use vizier_rules::{ActionKind, Operation};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    _: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Room door action");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [
        Operation::ValidateTarget {
            target,
            target_spec,
        },
        Operation::ConstInt { out: mask, value },
        Operation::ConstBool {
            out: change,
            value: unlock,
        },
        Operation::ApplyAction {
            kind: ActionKind::RoomDoorChange,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [parameter, player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if parameter != target
        || inputs.as_slice() != [*target, *mask, *change, *player]
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let selection = u8::try_from(*value)
        .ok()
        .and_then(RoomUnlock::from_tag)
        .ok_or_else(invalid)?;
    ProgramDecoder::new(program)?;
    if super::artifact_animation_render::mechanic_name(catalog, ability) == Some("room.unlock") {
        if ability
            .activation
            .as_ref()
            .is_none_or(|activation| activation.timing != crate::ActivationTiming::Sorcery)
            || !ability.targets.is_empty()
            || *target_spec != vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
            || selection == RoomUnlock::Both
            || !unlock
        {
            return Err(invalid());
        }
        // CR 709.5 supplies this action; it is not an extra printed ability line.
        return Ok(Vec::new());
    }
    let room = catalog
        .registries
        .subtypes
        .id_for("Room")
        .ok_or_else(invalid)?;
    if selection != RoomUnlock::Both
        || *target_spec != 1
        || ability.targets.len() != 1
        || ability.targets[0].predicate != crate::TargetPredicate::PermanentSubtypes(vec![room])
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        if *unlock {
            "Fully unlock target Room."
        } else {
            "Lock all doors of target Room."
        }
        .to_owned(),
    )])
}
