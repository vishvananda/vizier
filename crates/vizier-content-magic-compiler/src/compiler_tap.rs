use std::collections::BTreeSet;

#[path = "compiler_tap_opponents.rs"]
mod opponents;
pub(crate) use opponents::tap_opponents_creatures;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    AbilityAst, EffectRecipient, EffectSpec, ManaColor, TargetSpecControllerRelation,
    TargetSpecPredicate,
};

pub(crate) fn tap_target_for_mana_value(
    color: ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(
                TargetSpecPredicate::UntappedCreatureControlledBy(
                    TargetSpecControllerRelation::SourceController,
                ),
            )],
            vec![
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::AddControllerManaFromObjectManaValue {
                    output: crate::ManaValueOutput::Fixed(color),
                    object_index: 0,
                    additional: 0,
                    spend_restrictions: Vec::new(),
                },
            ],
            None,
        ),
        "spell.tap_target_for_mana_value",
        "mana.tap_target_for_mana_value",
    )
}

pub(super) fn lower_tap_target_for_mana_value(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::AddControllerManaFromObjectManaValue {
            output: crate::ManaValueOutput::Fixed(color),
            object_index: 0,
            additional: 0,
            spend_restrictions,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Spell
        || !spend_restrictions.is_empty()
        || spec.targets.len() != 1
        || spec.targets[0].predicate
            != TargetSpecPredicate::UntappedCreatureControlledBy(
                TargetSpecControllerRelation::SourceController,
            )
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let mana_kind = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::TapTargetForManaValue),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: mana_kind,
                value: *color as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::TapTargetForManaValue,
                inputs: vec![target, controller, mana_kind],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn tap_creatures_of_color(
    color: crate::ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    let selector = crate::compiler_object_set::creature_selector(Some(color), None);
    (
        crate::ability_spec::spell_effects(
            Vec::new(),
            vec![EffectSpec::SetChosenObjectsTapped {
                tapped: Some(true),
                selector: Some(selector),
                combat_roles: Vec::new(),
                restrict_next_untap: false,
            }],
            None,
        ),
        "spell.tap_color_creatures",
        "permanent.tap_color_creatures",
    )
}
