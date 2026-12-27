//! One program for a spell whose body depends on how it was cast.
//!
//! The fact of the cast does not change (CR 400.7d, 702.33d, 702.174d), so
//! "if this spell was kicked" is an ordinary condition around two bodies.
//! The ordinary spell frame lowers each body by itself, and this owner joins
//! them: `Query fact; If fact { paid } else { unpaid }`. The two bodies share
//! the announced targets and the parameters of the spell. A branch of the
//! joined program obeys the rules of any other conditional branch.
//!
//! The fact can also select the announced shape itself (CR 601.2b): another
//! target, another number of targets or other contributions. Then the spell
//! keeps both bodies as two forms, and the casting fact picks one.
use std::collections::BTreeMap;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, QueryKind, Register, ValueType, is_validated_target,
};

use super::cast_forms;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, CastingForm, NodeBody};
use crate::CastingBranchSpec;
use crate::compiler_program_sequence::bind_placed;

/// One program where only the program differs, and two forms where the
/// announcement or a contribution does.
pub(in crate::oracle_node) fn select(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    unpaid: NodeBody,
    paid: NodeBody,
    fact: QueryKind,
    branch: CastingBranchSpec,
) -> Lowered<NodeBody> {
    if cast_forms::differ_beside_program(&unpaid, &paid) {
        forms(lowering, ability, unpaid, paid, branch)
    } else {
        join(lowering, ability, unpaid, paid, fact)
    }
}

/// Rule 601.2b: the casting fact is fixed before the targets (601.2c), so
/// each form announces its own.
pub(in crate::oracle_node) fn forms(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    unpaid: NodeBody,
    paid: NodeBody,
    branch: CastingBranchSpec,
) -> Lowered<NodeBody> {
    let gap = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Ability", ability, NodeCapability::Engine(gap))
    };
    if unpaid.modes.is_some() || paid.modes.is_some() {
        return Err(gap(
            lowering,
            "mode choice that depends on a casting branch",
        ));
    }
    if cast_forms::has_shared_procedure(&unpaid) || cast_forms::has_shared_procedure(&paid) {
        return Err(gap(lowering, "resolution procedure in a casting branch"));
    }
    // The forms are modes to the catalog, so the limits of modes hold. A
    // spell resolves as its chosen form, so the engine reads the choice of a
    // library search or inspection from that form. It reads no other choice.
    if [&unpaid, &paid].iter().any(|body| {
        body.object_choice
            .as_ref()
            .is_some_and(|choice| !searches_library(choice))
            && vizier_content_magic::inspected_library_hand::decode(&body.program).is_none()
    }) {
        return Err(gap(lowering, "an object choice in one of several modes"));
    }
    let counts_x = |body: &NodeBody| {
        matches!(body.targets.as_slice(), [target]
            if target.count_binding == crate::TargetCountBinding::ExactlyChosenX)
    };
    if counts_x(&unpaid) != counts_x(&paid) {
        return Err(gap(
            lowering,
            "a chosen X target count in one of several modes",
        ));
    }
    cast_forms::two_forms(unpaid, paid, CastingForm::Branch(branch))
        .ok_or_else(|| gap(lowering, "frame facts that differ between casting branches"))
}

/// Join the two bodies of one spell. The work is linear in their instructions
/// and in the product of their few parameters and token definitions.
pub(in crate::oracle_node) fn join(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    mut unpaid: NodeBody,
    mut paid: NodeBody,
    fact: QueryKind,
) -> Lowered<NodeBody> {
    let gap = |lowering: &mut Lowering, gap: &'static str| {
        lowering.refuse("Ability", ability, NodeCapability::Engine(gap))
    };
    if unpaid.modes.is_some() || paid.modes.is_some() {
        return Err(gap(
            lowering,
            "mode choice that depends on a casting branch",
        ));
    }
    if unpaid.targets != paid.targets {
        return Err(gap(lowering, "targets that depend on a casting branch"));
    }
    // A delayed ability that the program creates belongs to the arm that
    // creates it, so one arm can share the child of the other.
    if unpaid.scheduled.is_none() {
        unpaid.scheduled.clone_from(&paid.scheduled);
    } else if paid.scheduled.is_none() {
        paid.scheduled.clone_from(&unpaid.scheduled);
    }
    if waits_outside_its_program(&unpaid) || waits_outside_its_program(&paid) {
        return Err(gap(lowering, "resolution procedure in a casting branch"));
    }
    // One ability has one list of contributions, and a creation installs the
    // whole list. An arm without a creation can share the list of the other.
    if unpaid.continuous.is_empty() {
        unpaid.continuous.clone_from(&paid.continuous);
    } else if !paid.continuous.is_empty() && paid.continuous != unpaid.continuous {
        return Err(gap(
            lowering,
            "contributions that differ between casting branches",
        ));
    }
    for keyword in &paid.keywords {
        if !unpaid.keywords.contains(keyword) {
            unpaid.keywords.push(*keyword);
        }
    }
    unpaid.keyword_actions.extend(&paid.keyword_actions);
    // Every other fact of the frame must be the same in both bodies.
    paid.continuous.clone_from(&unpaid.continuous);
    paid.keywords.clone_from(&unpaid.keywords);
    paid.keyword_actions.clone_from(&unpaid.keyword_actions);
    let other_program = std::mem::replace(&mut paid.program, unpaid.program.clone());
    let other_tokens = std::mem::replace(&mut paid.tokens, unpaid.tokens.clone());
    if paid != unpaid {
        return Err(gap(
            lowering,
            "frame facts that differ between casting branches",
        ));
    }
    combine(
        &mut unpaid.program,
        &mut unpaid.tokens,
        other_program,
        other_tokens,
        fact,
    )
    .ok_or_else(|| gap(lowering, "parameters that differ between casting branches"))?;
    Ok(unpaid)
}

/// A choice among the cards of the caster's library.
pub(super) fn searches_library(choice: &crate::ResolutionObjectChoiceSpec) -> bool {
    use crate::{AbilityZone::Library, TargetSpecPredicate};
    matches!(
        choice.predicate,
        TargetSpecPredicate::SourceControllerZoneCards { zone: Library, .. }
            | TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { zone: Library, .. }
            | TargetSpecPredicate::SourceControllerZoneCardsWithColors { zone: Library, .. }
            | TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
                zone: Library,
                ..
            }
            | TargetSpecPredicate::ZoneCards { zone: Library, .. }
    )
}

/// The engine asks for these before or between the instructions of the whole
/// program, so a branch cannot hold them.
fn waits_outside_its_program(body: &NodeBody) -> bool {
    body.object_choice.is_some()
        || body.number_choice.is_some()
        || body.payment.is_some()
        || body.payment_preparation.is_some()
        || body.payment_branches.is_some()
        || body.payment_alternate.is_some()
        || !body.continuous_grants.is_empty()
        || body.controller_sacrifice.is_some()
        || body.preselected_library
        || body.single_library_search
        || body.instruction_library_search
        || body.revealed_hand_library
        || body.optional_resolution
        || body.subgame.is_some()
        || !body.additional_costs.is_empty()
        || !body.resolution_objects.is_empty()
        || !body.emblem.is_empty()
        || body.effect_body.is_some()
}

/// Admit the joined program by the rules that the frame applies to a program
/// with any conditional instruction (CR 608.2c).
pub(in crate::oracle_node) fn admit(
    lowering: &mut Lowering,
    body: &ir::Ability,
    program: &mut Program,
) -> Lowered<()> {
    // The engine has a procedure for this complete program.
    if vizier_content_magic::decode_teamwork_draw_discard(program).is_none() {
        let empty = ir::Program {
            instructions: Vec::new(),
        };
        let instructions = if let ir::Ability::Spell { body, .. } = body {
            body
        } else {
            &empty
        };
        frame::admit_branches(lowering, instructions, program)?;
    }
    vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).map_err(|_| {
        lowering.refuse(
            "Ability",
            body,
            NodeCapability::Engine("casting branch program verification"),
        )
    })?;
    Ok(())
}

/// The parameters of one type, in the order of the program.
fn parameters(program: &Program, value_type: ValueType) -> impl Iterator<Item = Register> + '_ {
    program
        .parameters
        .iter()
        .copied()
        .filter(move |parameter| parameter.value_type == value_type)
}

/// Put the two programs below one test of the casting fact. A definition
/// parameter keeps its token, and a player parameter keeps its role: an
/// announced target or a player that the frame supplies.
fn combine(
    program: &mut Program,
    tokens: &mut Vec<crate::TokenSpec>,
    other: Program,
    other_tokens: Vec<crate::TokenSpec>,
    fact: QueryKind,
) -> Option<()> {
    if program.kind != other.kind
        || other.captures.iter().any(|capture| {
            program
                .captures
                .iter()
                .any(|held| held.tag == capture.tag && held != capture)
        })
    {
        return None;
    }
    // Each arm has registers and continuation slots of its own, so that a
    // rebuild after a choice reads each value from one definition. Arms with
    // the same parameters and tokens keep them.
    let placed = if program.parameters == other.parameters && *tokens == other_tokens {
        BTreeMap::new()
    } else {
        place(program, tokens, &other, other_tokens)?
    };
    let mut paid_ops = bind_placed(program, other, &placed)?;
    let next = crate::compiler::spell_cantrip::next_register_index(program)
        .zip(crate::compiler::spell_cantrip::next_register_index(
            &Program {
                operations: paid_ops.clone(),
                ..program.clone()
            },
        ))
        .map(|(left, right)| left.max(right))?;
    let condition = Register::new(next, ValueType::Bool);
    let mut unpaid_ops = std::mem::take(&mut program.operations);
    if paid_ops.pop() != Some(Operation::Return) || unpaid_ops.pop() != Some(Operation::Return) {
        return None;
    }
    let exit = shared_exit(&mut unpaid_ops, &mut paid_ops);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: condition,
            kind: fact,
            inputs: vec![],
        },
        Operation::If {
            condition,
            then_operations: paid_ops,
            else_operations: unpaid_ops,
        },
    ];
    if let Some((kind, operands)) = exit {
        let mut index = next;
        let mut inputs = Vec::with_capacity(operands.len());
        for value in operands {
            index = index.checked_add(1)?;
            let out = Register::new(index, ValueType::Int);
            program.operations.push(Operation::ConstInt { out, value });
            inputs.push(out);
        }
        program.operations.push(Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        });
    }
    program.operations.push(Operation::Return);
    Some(())
}

/// Both bodies end with the same exit of the resolving spell ("Exile this
/// spell."). That step is one instruction of the spell and needs a step of its
/// own, so take it out of both arms. The result states the exit.
fn shared_exit(
    unpaid: &mut Vec<Operation>,
    paid: &mut Vec<Operation>,
) -> Option<(ActionKind, Vec<i64>)> {
    let exit = spell_exit(unpaid)?;
    if spell_exit(paid).as_ref() != Some(&exit) {
        return None;
    }
    unpaid.pop();
    paid.pop();
    Some(exit)
}

/// The exit of the resolving spell that ends `operations`, with the constants
/// that it reads.
fn spell_exit(operations: &[Operation]) -> Option<(ActionKind, Vec<i64>)> {
    let Some(Operation::ApplyAction { kind, inputs, .. }) = operations.last() else {
        return None;
    };
    if !kind.is_resolving_spell_exit() {
        return None;
    }
    let constant = |register: &Register| {
        operations.iter().find_map(|operation| {
            if let Operation::ConstInt { out, value } = operation
                && out == register
            {
                Some(*value)
            } else {
                None
            }
        })
    };
    let values: Option<Vec<i64>> = inputs.iter().map(constant).collect();
    Some((*kind, values?))
}

/// The registers of `program` for the definition and player parameters of the
/// other program. A parameter without a partner is added at the end.
fn place(
    program: &mut Program,
    tokens: &mut Vec<crate::TokenSpec>,
    other: &Program,
    other_tokens: Vec<crate::TokenSpec>,
) -> Option<BTreeMap<u16, Register>> {
    // The engine gives the n-th definition parameter the n-th token.
    if parameters(program, ValueType::Definition).count() != tokens.len()
        || parameters(other, ValueType::Definition).count() != other_tokens.len()
    {
        return None;
    }
    let original = program.clone();
    let mut next = crate::compiler::spell_cantrip::next_register_index(program)?;
    let mut append = |program: &mut Program, value_type| {
        let value = Register::new(next, value_type);
        next = next.checked_add(1)?;
        program.parameters.push(value);
        Some(value)
    };
    let mut placed = BTreeMap::new();
    for (parameter, token) in parameters(other, ValueType::Definition).zip(other_tokens) {
        let value = if let Some(index) = tokens.iter().position(|held| *held == token) {
            parameters(program, ValueType::Definition).nth(index)?
        } else {
            tokens.push(token);
            append(program, ValueType::Definition)?
        };
        placed.insert(parameter.index, value);
    }
    let mut taken = [0_usize; 2];
    for parameter in parameters(other, ValueType::Player) {
        let target = is_validated_target(other, parameter);
        let ordinal = &mut taken[usize::from(target)];
        let partner = parameters(&original, ValueType::Player)
            .filter(|held| is_validated_target(&original, *held) == target)
            .nth(*ordinal);
        *ordinal += 1;
        let value = match partner {
            Some(value) => value,
            None => append(program, ValueType::Player)?,
        };
        placed.insert(parameter.index, value);
    }
    Some(placed)
}
