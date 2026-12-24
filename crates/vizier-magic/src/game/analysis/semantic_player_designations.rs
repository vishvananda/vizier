//! Per-controller activation limits reveal no identity after their source is hidden.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::Closure;
use crate::game::analysis::semantic_history::History;
use crate::state::{ObjectReference, PlayerState, RulesSource};
use crate::{SemanticDesignation, SimulationError};

pub(super) fn export(
    closure: &mut Closure<'_>,
    player: &PlayerState,
    history: &mut History,
) -> Result<Vec<SemanticDesignation>, SimulationError> {
    let visible = player
        .designations
        .iter()
        .filter(|record| {
            if !crate::game::ability_resolutions::per_ability_use(record.kind) {
                return true;
            }
            match &record.source {
                // A concealed source drops only this marker; every other kind
                // still refuses it. The activation was public, so an
                // opponent's sampled roots may allow a second forecast that
                // upkeep. A future concealed-source identity would close this.
                RulesSource::Object(ObjectReference::Live(source)) => {
                    closure.engine.rules_query().object(*source).is_some()
                        && (closure
                            .engine
                            .viewer_controls_player(closure.context.view.viewer, player.id)
                            || closure.context.bound_object(*source).is_ok())
                }
                // A departed incarnation cannot activate again.
                RulesSource::Object(ObjectReference::LastKnown(_)) => false,
                RulesSource::Rule(_) | RulesSource::Format(_) | RulesSource::Ability(_) => true,
            }
        })
        .cloned()
        .collect::<Vec<_>>();
    closure.designations(&visible, history)
}
