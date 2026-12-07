//! Whole controlled-object tap changes share the object-set selector owner.
use crate::{AbilityKind, EffectRecipient, EffectSpec};
use vizier_rules::{Operation, Program, ProgramKind, Register, ValueType};
pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::SetChosenObjectsTapped {
        tapped: Some(tapped),
        selector: Some(selector),
        combat_roles,
        restrict_next_untap: false,
    } = effect
    else {
        return None;
    };
    if !combat_roles.is_empty() || selector.controller != Some(EffectRecipient::AbilityController) {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    let controller = Register::new(1, ValueType::Player);
    let mut registers = crate::compiler_object_set::RegisterAllocator::after(controller);
    let mut operations = crate::compiler_object_set::set_tapped_operations(
        selector,
        None,
        Some((EffectRecipient::AbilityController, controller)),
        *tapped,
        &mut registers,
    )?;
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: match kind {
            AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
        },
        parameters: vec![ability, controller],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            vizier_rules::Capability::RegionQuery,
            vizier_rules::Capability::CandidateSelection,
            vizier_rules::Capability::CoreAction(vizier_rules::ActionKind::SetObjectTapped),
        ]),
        operations,
    })
}
