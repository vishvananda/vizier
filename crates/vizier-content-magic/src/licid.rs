//! The typed, paid-ending Aura transformation program shared by all Licids.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[must_use]
pub fn resolution_program(end_cost: crate::ManaKind, enchant_ability_ordinal: u32) -> Program {
    let target = Register::new(0, ValueType::Target);
    let cost = Register::new(1, ValueType::Int);
    let enchant = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::ReversibleAuraForm),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: cost,
                value: crate::mana_kind_program_tag(end_cost),
            },
            Operation::ConstInt {
                out: enchant,
                value: i64::from(enchant_ability_ordinal),
            },
            Operation::ApplyAction {
                kind: ActionKind::ReversibleAuraForm,
                inputs: vec![target, cost, enchant],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode_resolution(program: &Program) -> Option<(crate::ManaKind, u32)> {
    let [
        _,
        Operation::ConstInt { value, .. },
        Operation::ConstInt { value: enchant, .. },
        _,
        _,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let cost = crate::mana_kind_from_program_tag(*value)?;
    let enchant = u32::try_from(*enchant).ok()?;
    (*program == resolution_program(cost, enchant)).then_some((cost, enchant))
}

/// The enchant ability this transformation grants, in its definition owner's
/// domain. It is not intrinsic to the creature's printed face.
#[must_use]
pub fn enchant_ability<'a>(
    catalog: &'a crate::DefinitionCatalog,
    parent: &crate::AbilityDefinition,
) -> Option<&'a crate::AbilityDefinition> {
    let (_, ordinal) = decode_resolution(catalog.program(parent.programs.resolution?)?)?;
    let enchant = catalog.ability(catalog.ability_on_owner(parent.owner, ordinal)?)?;
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let [target] = enchant.targets.as_slice() else {
        return None;
    };
    (enchant.traits.contains(&crate::AbilityTrait::AuraSpell)
        && target.minimum == 1
        && target.maximum == 1
        && target.predicate == crate::TargetPredicate::PermanentTypes(vec![creature]))
    .then_some(enchant)
}
