//! The one rule for resolution programs whose later effect waits for a
//! player's decision: which of them the shared instruction evaluator stages
//! and resumes after each decision (rules 608.2c and 608.2d).
//!
//! The engine's load-time gate and its evaluator and the compiler's node
//! lowering all ask this module, so the compiler admits exactly the
//! sequences the engine can stage.

use vizier_rules::{
    ActionKind, ActionSuspension, Capability, Program, ProgramAction, ProgramKind,
    inspect_invocations,
};

/// A scry or surveil (rules 701.22a and 701.25a) in a program that has
/// other effects. The evaluator performs the effects in order, so the
/// look at the library sees the draws, destruction, damage, counters,
/// tokens and continuous effects before it, and the draws after it see the
/// reorder. A program holds the reorder when it also draws, deals damage,
/// destroys, makes a token or a continuous effect, resolves from a trigger,
/// or counters or relocates an object around an inspection of the top.
#[must_use]
pub fn reorder_follows_effects(program: &Program) -> bool {
    let has = |capability: Capability| program.required_capabilities.contains(&capability);
    let action = |kind: ActionKind| has(Capability::CoreAction(kind));
    action(ActionKind::ReorderRegionTop)
        && (has(Capability::CreateTokenProposal)
            || action(ActionKind::CreateContinuousEffect)
            || action(ActionKind::DestroyObject)
            || has(Capability::DrawProposal)
            || has(Capability::DamageProposal)
            || program.kind == ProgramKind::TriggerResolution
            || (action(ActionKind::InspectLibraryTop)
                && (action(ActionKind::CounterStackObject) || action(ActionKind::RelocateObject))))
}

/// Whether the only actions of the program that wait for a decision are
/// reorders of the top of a library, and the engine stages the program
/// around them. A program with another decision stays with the shapes that
/// name it.
#[must_use]
pub fn stages_scry_in_sequence(program: &Program) -> bool {
    let invocations = inspect_invocations(program);
    let mut waits = invocations
        .actions
        .iter()
        .filter(|action| {
            !matches!(
                action
                    .kind
                    .invocation_suspension(action.integer_inputs.len()),
                ActionSuspension::Never
            )
        })
        .peekable();
    waits.peek().is_some()
        && waits.all(|action| action.kind == ActionKind::ReorderRegionTop)
        && reorder_follows_effects(program)
}

/// The fixed life gain is committed before the player chooses among
/// creatures tied for least toughness. Return the first instruction the
/// cursor must still run. Both effects must belong to the same player.
#[must_use]
pub fn bolster_after_life_gain(program: &Program) -> Option<usize> {
    use vizier_rules::Operation;
    if let [
        Operation::ConstInt { out: life, value },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::LifeChange,
            inputs: gained,
        },
        Operation::ConstInt { out: amount, .. },
        Operation::ApplyAction {
            kind: ActionKind::Bolster,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        let [player] = program.parameters.as_slice() else {
            return None;
        };
        return (*value > 0
            && gained.as_slice() == [*player, *life]
            && inputs.as_slice() == [*player, *amount])
        .then_some(2);
    }
    None
}
