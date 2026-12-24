//! Restore a repeated coin-flip prompt without importing authoritative RNG.

use super::{pending_meta, record_pending};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::state::{ObjectReference, ObjectRole, TargetRef};
use crate::{
    AnalysisHandle, MagicEngine, MagicOutcome, SemanticPendingCoinFlip, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingCoinFlip,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || !players.contains(&choice.controller)
        || !players.contains(&choice.target)
        || choice.target == choice.controller
        || choice.stake <= 0
        || choice.stake.count_ones() != 1
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || !graph
            .stack
            .iter()
            .any(|entry| entry.object == choice.spell && entry.spell.is_some())
    {
        return Err(Error::InvalidObservation);
    }
    let spell = *bindings
        .get(&choice.spell)
        .ok_or(Error::InvalidObservation)?;
    let Some(object) = engine.state.objects().get(spell) else {
        return Err(Error::InvalidObservation);
    };
    let ObjectRole::Spell(spell_state) = &object.role else {
        return Err(Error::InvalidObservation);
    };
    let targets = spell_state.choices.targets().collect::<Vec<_>>();
    let program = engine
        .pack
        .catalog()
        .program(spell_state.program)
        .ok_or(Error::InvalidObservation)?;
    if spell_state.controller != choice.controller
        || targets.len() != 1
        || targets[0] != &TargetRef::Player(choice.target)
        || !repeating_life_stakes(program)
    {
        return Err(Error::InvalidObservation);
    }
    if graph.resolving
        != Some(crate::SemanticResolvingReference::Object(
            crate::SemanticObjectReference::Present(choice.spell),
        ))
        || engine.active_flow().stack.resolving != Some(ObjectReference::Live(spell))
    {
        return Err(Error::InvalidObservation);
    }
    let meta = pending_meta(engine, choice.command_player);
    engine.in_flight = Some(
        InFlightAction::after_boundary(
            &engine.state,
            meta,
            InFlightSubject::ResolutionSpell(spell),
            choice.decision_player,
            InFlightStage::CoinFlipDecision {
                target: choice.target,
                controller: choice.controller,
                stake: choice.stake,
            },
        )
        .map_err(|_| Error::InvalidObservation)?,
    );
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_value_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedValueChoice(pending));
    Ok(())
}

/// A generic flip or an unrelated validation must never reconstruct a
/// pending decision about the next stake.
fn repeating_life_stakes(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ProgramKind, ValueType};
    if program.kind != ProgramKind::Resolution || !program.captures.is_empty() {
        return false;
    }
    let (ability, tail) = match (program.parameters.as_slice(), program.operations.as_slice()) {
        // Older packs validate the opponent at the spell boundary.
        ([ability], tail) => (ability, tail),
        (
            [opponent, controller, ability],
            [
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                tail @ ..,
            ],
        ) if target == opponent
            && opponent.value_type == ValueType::Player
            && controller.value_type == ValueType::Player =>
        {
            (ability, tail)
        }
        _ => return false,
    };
    ability.value_type == ValueType::Ability
        && matches!(tail,[
        Operation::ConstBool{out,value:true},
        Operation::ApplyAction{kind:ActionKind::ResolveRandomBinaryOutcome,inputs,continuation_slot:None,item_bound:1},
        Operation::Return
    ] if inputs.as_slice()==[*ability,*out])
}
