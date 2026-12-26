//! Room door effects and the rule-supplied paid unlocks share one typed action.
use crate::{AbilityKind, EffectRecipient, EffectSpec, RoomUnlock};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::RoomDoorChange {
        selection,
        unlock,
        recipient,
    } = effect
    else {
        return None;
    };
    if !matches!(recipient, EffectRecipient::Source | EffectRecipient::Target) {
        return None;
    }
    Some(door_program(
        *selection,
        *unlock,
        *recipient == EffectRecipient::Source,
        kind,
    ))
}

pub(crate) fn door_program(
    selection: RoomUnlock,
    unlock: bool,
    source: bool,
    kind: AbilityKind,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let mask = Register::new(2, ValueType::Int);
    let change = Register::new(3, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target, player],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::CoreAction(ActionKind::RoomDoorChange),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: if source {
                    vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC
                } else {
                    1
                },
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(selection.tag()),
            },
            Operation::ConstBool {
                out: change,
                value: unlock,
            },
            Operation::ApplyAction {
                kind: ActionKind::RoomDoorChange,
                inputs: vec![target, mask, change, player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn has_room_faces(card: &crate::NormalizedCard) -> bool {
    card.layout == crate::Layout::Split
        && card.faces.len() == 2
        && card
            .faces
            .iter()
            .all(|face| face.type_line.subtypes.iter().any(|name| name == "Room"))
}

/// Every internal companion has a higher number: the first counts down from
/// the top of the range, and the later grants of one ability from its eighth.
const PRINTED_ORDINALS: u32 = u32::MAX / 16;

/// Numbers the abilities of both doors in one row. An internal companion, such
/// as an ability that a door grants, keeps its number: the ability that
/// supplies it names that number (rules 709.5e and 613.1f).
pub(super) fn assign_ordinals(abilities: &mut [crate::CompiledAbility]) {
    for (ordinal, ability) in abilities.iter_mut().enumerate() {
        if ability.ordinal < PRINTED_ORDINALS {
            ability.ordinal = u32::try_from(ordinal).expect("bounded card abilities");
        }
    }
}
