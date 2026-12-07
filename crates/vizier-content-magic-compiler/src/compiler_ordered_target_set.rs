//! Lift individual effects to the legal members of one announced target group.
use crate::{AbilitySpec, CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec, kind: ProgramKind, maximum: u16) -> Option<Program> {
    if !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&maximum) {
        return None;
    }
    let mut program = crate::compiler_program_sequence::sequence_with(spec, |leaf| {
        lower_leaf(leaf, kind, maximum)
    })?;
    let parameter = program
        .parameters
        .iter()
        .position(|p| p.value_type == ValueType::TargetSet)?;
    let targets = program.parameters[parameter];
    let ability = if let Some(ability) = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Ability)
        .copied()
    {
        program.parameters.remove(parameter);
        ability
    } else {
        let ability = Register::new(
            crate::compiler::spell_cantrip::next_register_index(&program)?,
            ValueType::Ability,
        );
        program.parameters[parameter] = ability;
        ability
    };
    // CR 608.2b checks the announced targets at the start of resolution.
    // Instructions share this selection even when one changes a target's state.
    program
        .required_capabilities
        .insert(Capability::CandidateSelection);
    program.operations.insert(
        0,
        Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![ability],
            maximum,
        },
    );
    program.kind = kind;
    Some(program)
}

fn lower_leaf(spec: &AbilitySpec, program_kind: ProgramKind, maximum: u16) -> Option<Program> {
    let targets = Register::new(0, ValueType::TargetSet);
    let (capabilities, mut operations) = match spec.effects.as_slice() {
        [
            EffectSpec::SetTapped {
                recipient: EffectRecipient::AnnouncedTargets,
                tapped,
            },
        ] => target_action(targets, maximum, ActionKind::SetObjectTapped, *tapped),
        [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::AnnouncedTargets,
                regeneration_allowed,
            },
        ] => target_action(
            targets,
            maximum,
            ActionKind::DestroyObjects,
            *regeneration_allowed,
        ),
        [
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(counter),
                amount: CounterChangeAmount::Fixed(amount),
                recipient: EffectRecipient::AnnouncedTargets,
            }),
        ] if *amount > 0 => (
            vec![Capability::CounterChangeProposal],
            vizier_content_magic::target_counter_batch(
                targets,
                maximum,
                [
                    Register::new(1, ValueType::Int),
                    Register::new(2, ValueType::Int),
                    Register::new(3, ValueType::Target),
                ],
                *counter,
                *amount,
            )
            .into(),
        ),
        [
            EffectSpec::Primitive(EffectPrimitive::Draw {
                recipient: EffectRecipient::AbilityController,
                ..
            }),
        ] => return crate::compiler::lower_one_effect_spec(spec),
        _ => return crate::compiler_player_events::lower_controller_leaf(spec),
    };
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: program_kind,
        parameters: vec![targets],
        captures: Vec::new(),
        required_capabilities: capabilities.into_iter().collect(),
        operations,
    })
}

fn target_action(
    targets: Register,
    maximum: u16,
    kind: ActionKind,
    value: bool,
) -> (Vec<Capability>, Vec<Operation>) {
    let objects = Register::new(1, ValueType::ObjectSet);
    let state = Register::new(2, ValueType::Bool);
    (
        vec![Capability::CandidateSelection, Capability::CoreAction(kind)],
        super::super::target_action::object_set_flag_action(
            kind,
            value,
            maximum,
            [targets, objects, state],
        )
        .into(),
    )
}
