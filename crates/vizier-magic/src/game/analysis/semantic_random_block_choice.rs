//! The public pile prefix of an effect-owned random block declaration.

use std::collections::BTreeMap;

use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::{
    CommandOrigin, MagicEngine, SemanticObjectChoiceOrigin, SemanticPendingObjectChoice,
    SemanticPendingSubject, SimulationError,
};

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
    cursor: &InFlightAction,
) -> Result<Option<SemanticPendingObjectChoice>, SimulationError> {
    let InFlightSubject::SpecialAction(effect) = cursor.subject else {
        return Ok(None);
    };
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
        || cursor.meta.origin != CommandOrigin::Player
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || cursor.mana_ability.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.spent_floating.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || chosen.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || crate::game::random_block_assignment::decision_player(engine, effect)
            != Some(cursor.decision_player)
        || crate::game::random_block_assignment::current_candidates(engine, effect, chosen).as_ref()
            != Some(candidates)
        || engine.validate_in_flight().is_err()
    {
        return Ok(None);
    }
    let effect = crate::game::analysis::semantic_references::effect_handles(engine)?
        .get(&effect)
        .copied()
        .ok_or(SimulationError::IncompleteKnowledge)?;
    let bind = |objects: &[vizier_core::ObjectId]| {
        objects
            .iter()
            .map(|object| context.bound_object(*object))
            .collect::<Result<Vec<_>, _>>()
    };
    Ok(Some(SemanticPendingObjectChoice {
        subject: SemanticPendingSubject::SpecialAction(effect),
        origin: SemanticObjectChoiceOrigin::Direct,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        candidates: bind(candidates)?,
        chosen: bind(chosen)?,
        retained_candidates: BTreeMap::new(),
        inspected: Vec::new(),
        ordered_inspection: Vec::new(),
        explicit_look: false,
    }))
}
