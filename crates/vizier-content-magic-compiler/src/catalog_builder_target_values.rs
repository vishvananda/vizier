//! The read-only programs that the computed bounds of target predicates read
//! (rules 601.2c and 608.2b). One program row belongs to one input atom, in
//! the order of the target groups and their inputs.
//!
//! Work: one walk of the target groups of an ability.

use vizier_content_magic::{
    AbilityDefinition, CatalogAssembler, CatalogError, ProgramId, TargetGroupDefinition,
    TargetPredicate, TargetPredicateInput,
};
use vizier_rules::Program;

use super::CompiledAbility;
use crate::{TargetSpec, TargetSpecPredicate};

/// Each read-only program of the groups, in order.
fn values(targets: &[TargetSpec]) -> impl Iterator<Item = &Program> {
    targets
        .iter()
        .flat_map(|target| target.predicate.read_programs())
}

/// The programs of the predicate that a trigger tests on its subject. Their
/// rows follow those of the targets.
fn trigger_values(ability: &CompiledAbility) -> impl Iterator<Item = &Program> {
    ability
        .spec
        .trigger
        .iter()
        .flat_map(|trigger| &trigger.object_filter)
        .flat_map(TargetSpecPredicate::read_programs)
}

/// The program that accepts a player, inside the wrappers of one group.
fn player_program(mut predicate: &TargetPredicate) -> Option<ProgramId> {
    loop {
        if let TargetPredicate::UpToCount { inner, .. }
        | TargetPredicate::Related { inner, .. }
        | TargetPredicate::SameController(inner)
        | TargetPredicate::SameOwner(inner) = predicate
        {
            predicate = inner;
        } else if let TargetPredicate::PlayerHolding { program } = predicate {
            return Some(*program);
        } else {
            return None;
        }
    }
}

/// The inputs of one group, in the order of `computed_bounds`: those of its
/// wrappers from the outside in, then those of the object predicate.
fn definition_inputs(mut predicate: &TargetPredicate) -> Vec<&TargetPredicateInput> {
    let mut found = Vec::new();
    loop {
        match predicate {
            TargetPredicate::UpToCount { count, inner } => {
                found.push(count);
                predicate = inner;
            }
            TargetPredicate::Related { relation, inner } => {
                found.extend(relation.input());
                predicate = inner;
            }
            TargetPredicate::SameController(inner) | TargetPredicate::SameOwner(inner) => {
                predicate = inner;
            }
            _ => break,
        }
    }
    if let TargetPredicate::ObjectMatching { inputs, .. }
    | TargetPredicate::KindsMatching { inputs, .. } = predicate
    {
        found.extend(inputs);
    } else if let TargetPredicate::StackObject(vizier_content_magic::StackObjectTarget {
        matching: Some(matching),
        ..
    }) = predicate
    {
        found.extend(&matching.inputs);
    }
    found
}

/// The number of program rows that the ability's targets add.
pub(super) fn count(ability: &CompiledAbility) -> usize {
    values(&ability.spec.targets).count()
        + trigger_values(ability).count()
        + ability
            .modes
            .iter()
            .map(|mode| values(&mode.targets).count())
            .sum::<usize>()
}

/// Push the programs of these groups and name their rows in order.
pub(super) fn push(
    catalog: &mut CatalogAssembler,
    targets: &[TargetSpec],
) -> Result<Vec<ProgramId>, CatalogError> {
    values(targets)
        .map(|value| {
            let id = catalog.next_program_id()?;
            catalog.push_program(value.clone());
            Ok(id)
        })
        .collect()
}

/// Push the programs of the trigger's subject and name their rows in order.
pub(super) fn push_trigger(
    catalog: &mut CatalogAssembler,
    ability: &CompiledAbility,
) -> Result<Vec<ProgramId>, CatalogError> {
    trigger_values(ability)
        .map(|value| {
            let id = catalog.next_program_id()?;
            catalog.push_program(value.clone());
            Ok(id)
        })
        .collect()
}

/// The rows that a definition names, each with the program that fills it.
pub(super) fn bindings(
    source: &CompiledAbility,
    definition: &AbilityDefinition,
) -> Vec<(ProgramId, Program)> {
    let mut bindings = Vec::new();
    bind(&mut bindings, &source.spec.targets, &definition.targets);
    if let Some(filter) = definition
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.object_filter.as_ref())
    {
        let rows = definition_inputs(filter).into_iter().filter_map(|input| {
            if let TargetPredicateInput::Counted { program, .. } = input {
                Some(*program)
            } else {
                None
            }
        });
        bindings.extend(rows.zip(trigger_values(source).cloned()));
    }
    if let Some(choice) = &definition.mode_choice {
        for (mode, compiled) in choice.modes.iter().zip(&source.modes) {
            bind(&mut bindings, &compiled.targets, &mode.targets);
        }
    }
    bindings
}

fn bind(
    bindings: &mut Vec<(ProgramId, Program)>,
    specs: &[TargetSpec],
    groups: &[TargetGroupDefinition],
) {
    let rows = groups.iter().flat_map(|group| {
        definition_inputs(&group.predicate)
            .into_iter()
            .filter_map(|input| match input {
                TargetPredicateInput::Counted { program, .. } => Some(*program),
                TargetPredicateInput::Source
                | TargetPredicateInput::Controller
                | TargetPredicateInput::Subtype(_)
                | TargetPredicateInput::ChosenX
                | TargetPredicateInput::EventPlayer
                | TargetPredicateInput::SourceSuccessor
                | TargetPredicateInput::EventSuccessor
                | TargetPredicateInput::DefendingPlayer
                | TargetPredicateInput::ActivePlayer
                | TargetPredicateInput::EventObject(_)
                | TargetPredicateInput::ControllerGraveyardSize
                | TargetPredicateInput::SourceTimesKicked
                | TargetPredicateInput::ScaledX { .. }
                | TargetPredicateInput::EventAmount => None,
            })
            .chain(player_program(&group.predicate))
    });
    bindings.extend(rows.zip(values(specs).cloned()));
}
