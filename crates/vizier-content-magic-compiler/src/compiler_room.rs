//! Room door effects and the rule-supplied paid unlocks share one typed action.
use crate::{AbilityKind, EffectRecipient, EffectSpec, RoomDoor, RoomUnlock};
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
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let mask = Register::new(2, ValueType::Int);
    let change = Register::new(3, ValueType::Bool);
    Some(Program {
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
                target_spec: if *recipient == EffectRecipient::Source {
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
                value: *unlock,
            },
            Operation::ApplyAction {
                kind: ActionKind::RoomDoorChange,
                inputs: vec![target, mask, change, player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn has_room_faces(card: &crate::NormalizedCard) -> bool {
    card.layout == crate::Layout::Split
        && card.faces.len() == 2
        && card
            .faces
            .iter()
            .all(|face| face.type_line.subtypes.iter().any(|name| name == "Room"))
}

pub(super) fn intrinsic_face(
    mana_symbols: &[String],
    index: usize,
    ruleset: &vizier_rules::Ruleset,
    abilities: &mut Vec<crate::CompiledAbility>,
    coverage: &mut crate::CardCoverage,
) {
    let Some(symbols) = mana_symbols
        .iter()
        .map(|symbol| crate::compiler_activated::parse_mana_symbol(symbol))
        .collect::<Option<Vec<_>>>()
    else {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedSyntax,
            face: Some(index),
            ability: None,
            source_start: 0,
            source_end: 0,
            detail: "Unsupported Room unlock mana cost".to_owned(),
        });
        return;
    };
    let mut activation =
        crate::ability_spec::ordinary_activation(crate::ManaCostExpr { symbols }, false);
    activation.timing = crate::ActivationTiming::Sorcery;
    let selection = RoomUnlock::Door(if index == 0 {
        RoomDoor::Left
    } else {
        RoomDoor::Right
    });
    let ordinal = abilities
        .iter()
        .filter(|ability| ability.face_index as usize == index)
        .map(|ability| ability.ordinal as usize)
        .max()
        .map_or(0, |ordinal| ordinal + 1);
    crate::compiler::lower_and_record(
        crate::compiler::LowerRequest {
            ast: crate::ability_spec::activated_effects(
                activation,
                Vec::new(),
                vec![EffectSpec::RoomDoorChange {
                    selection,
                    unlock: true,
                    recipient: EffectRecipient::Source,
                }],
                None,
            ),
            syntax: "structured.room_unlock",
            mechanic: "room.unlock",
            source: String::new(),
            face: index,
            ability: ordinal,
        },
        ruleset,
        abilities,
        coverage,
    );
}

pub(super) fn assign_ordinals(abilities: &mut [crate::CompiledAbility]) {
    for (ordinal, ability) in abilities.iter_mut().enumerate() {
        ability.ordinal = u32::try_from(ordinal).expect("bounded card abilities");
    }
}
