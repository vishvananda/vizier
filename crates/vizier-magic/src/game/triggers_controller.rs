use vizier_content_magic::TriggerControllerScope;
use vizier_core::{ObjectId, PlayerId};

use super::EngineFault;
use crate::game::query::RulesQuery;

pub(super) fn for_active_player(
    query: RulesQuery<'_>,
    source: ObjectId,
    scope: TriggerControllerScope,
    source_controller: PlayerId,
    attached_controller: Option<PlayerId>,
    uses_attached: bool,
    active: Option<PlayerId>,
) -> Result<Option<PlayerId>, EngineFault> {
    if query.object(source).is_none() || query.player(source_controller).is_none() {
        return Ok(None);
    }
    Ok(match scope {
        TriggerControllerScope::Any => (!uses_attached
            || (active.is_some() && attached_controller == active))
            .then_some(source_controller),
        TriggerControllerScope::SourceController => {
            (Some(source_controller) == active).then_some(source_controller)
        }
        TriggerControllerScope::AttachedController => {
            let controller =
                attached_controller.ok_or(EngineFault::TriggerConditionProgramUnhandled)?;
            (Some(controller) == active).then_some(controller)
        }
        TriggerControllerScope::OpponentOfSourceController => active
            .is_some_and(|active| query.players_are_opponents(source_controller, active))
            .then_some(source_controller),
        TriggerControllerScope::ChosenPlayer => query
            .chosen_player(source)
            .is_some_and(|chosen| Some(chosen) == active)
            .then_some(source_controller),
    })
}

pub(in crate::game) fn observation_matches_in(
    game: &crate::state::GameInstanceState,
    scope: TriggerControllerScope,
    source_controller: PlayerId,
    observed_controller: Option<PlayerId>,
) -> bool {
    match scope {
        TriggerControllerScope::Any => true,
        TriggerControllerScope::SourceController => observed_controller == Some(source_controller),
        TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => false,
        TriggerControllerScope::OpponentOfSourceController => {
            observed_controller.is_some_and(|controller| {
                crate::state::players_are_opponents(game, source_controller, controller)
            })
        }
    }
}
