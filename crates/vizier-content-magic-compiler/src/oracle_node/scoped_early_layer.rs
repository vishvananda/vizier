//! The guard of a change that layers 1 to 5 make (rules 613.1 and 613.8).
use oracle_ir_grammar::model::ir;

use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::frame::NodeAbility;
use super::{Guard, TYPE, guard_program};
use crate::EffectCondition;

/// Whether an instruction of a static program changes something that
/// layers 1 to 5 set (rule 613.1).
fn in_early_layer(operation: &vizier_rules::Operation) -> bool {
    use vizier_rules::ContributionKind as Kind;
    matches!(
        operation,
        vizier_rules::Operation::EmitContribution {
            kind: Kind::ChangeCardTypes
                | Kind::SetColor
                | Kind::SetColorSet
                | Kind::AddColorSet
                | Kind::SetSourceChosenColor
                | Kind::AddSourceChosenColor
                | Kind::SetController
                | Kind::SetControllerToCapturedPlayer
                | Kind::SetControllerToMonarch
                | Kind::SetCreatureType
                | Kind::AddChosenSubtype
                | Kind::SetCreatureTypesFromSet
                | Kind::SetBasicLandType
                | Kind::SetNonbasicLandType
                | Kind::Animate
                | Kind::AnimateNoncreatureArtifactManaValue
                | Kind::SetCardName
                | Kind::GrantSupertype
                | Kind::RemoveSupertype,
            ..
        }
    )
}

/// The catalog conditions that read the turn or the source's counters alone.
fn reads_no_characteristic(condition: &EffectCondition) -> bool {
    condition.is_source_controller_turn()
        || matches!(
            condition,
            EffectCondition::SourceCounterCountExact { .. }
                | EffectCondition::SourceCounterCountAtLeast { .. }
        )
}

/// Whether each change is one of the equipped or enchanted permanent itself,
/// whose selector can hold the tapped state.
fn changes_the_host(nodes: &[NodeAbility]) -> bool {
    let host = crate::StaticObjectRelation::AttachedToSource;
    nodes.iter().all(|node| {
        matches!(node, NodeAbility::Static(node)
        if node.contribution.as_ref().is_none_or(|it| it.selector.object_relation == host)
            && node.effects.iter().all(|effect| matches!(
                effect,
                crate::EffectSpec::StaticPowerToughness { selector, .. }
                    if selector.object_relation == host
            )))
    })
}

/// A change that layers 1 to 5 make needs a guard that reads nothing that
/// they set (rule 613.8). The catalog's condition is read through the layers;
/// the program of the same words may not be.
pub(super) fn before_types_form(
    lowering: &mut Lowering,
    printed: &ir::Condition,
    guard: Guard,
    then: &[NodeAbility],
) -> Guard {
    // "As long as equipped creature is tapped" can guard a change of other
    // permanents only as a condition of its own.
    if matches!(guard, Guard::AttachedTapped(_))
        && !changes_the_host(then)
        && let Some(program) = lowering.trial(|lowering| guard_program(lowering, printed))
    {
        return Guard::Condition(EffectCondition::Program(Box::new(program)));
    }
    let layered = matches!(
        &guard,
        Guard::Condition(condition)
            if !matches!(condition, EffectCondition::Program(_))
                && !reads_no_characteristic(condition)
    );
    let early = then.iter().any(|node| {
        matches!(node, NodeAbility::Static(node) if node.program.operations.iter().any(in_early_layer))
    });
    if layered
        && early
        && let Some(program) = lowering.trial(|lowering| guard_program(lowering, printed))
        && vizier_content_magic::reads_before_type_layer(&program)
    {
        return Guard::Condition(EffectCondition::Program(Box::new(program)));
    }
    guard
}

/// Whether the engine answers the condition of this change after the changes
/// that it depends on: a change of types or colors (rule 613.8a).
fn waits_for_dependencies(operation: &vizier_rules::Operation) -> bool {
    use vizier_rules::ContributionKind as Kind;
    matches!(
        operation,
        vizier_rules::Operation::EmitContribution {
            kind: Kind::ChangeCardTypes
                | Kind::Animate
                | Kind::AnimateNoncreatureArtifactManaValue
                | Kind::SetColor
                | Kind::SetColorSet
                | Kind::AddColorSet
                | Kind::SetSourceChosenColor
                | Kind::AddSourceChosenColor
                | Kind::SetCreatureType
                | Kind::AddChosenSubtype
                | Kind::SetCreatureTypesFromSet
                | Kind::SetBasicLandType
                | Kind::SetNonbasicLandType
                | Kind::GrantSupertype
                | Kind::RemoveSupertype,
            ..
        }
    )
}

/// A condition can guard a change of types or colors: the engine orders the
/// change after what its condition reads (rule 613.8). A change of control or
/// of a name takes no such guard.
pub(super) fn refuse_early_layer(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    condition: &EffectCondition,
    program: &vizier_rules::Program,
) -> Lowered<()> {
    // A guard program that only a declaration can ask reads what later
    // layers set.
    let settled = !matches!(
        condition,
        EffectCondition::Program(program)
            if !vizier_content_magic::guards_static_ability(program)
    );
    if program.operations.iter().any(|operation| {
        in_early_layer(operation) && !(settled && waits_for_dependencies(operation))
    }) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("condition of a change in layers 1 to 5"),
        ));
    }
    Ok(())
}
