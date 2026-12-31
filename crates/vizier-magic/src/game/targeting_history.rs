//! Event-time friendly targeting, retained even when the permanent has no trigger yet.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    HistoryObservation, HistoryObservationKind, MagicEventKind, MagicState, ObjectReference,
    ObjectRole,
};
use vizier_content_magic::TriggerObservationCondition;
use vizier_core::ObjectId;

pub(super) fn observe(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &crate::state::CharacteristicRules,
    event: &MagicEventKind,
    facts: &mut super::turn_history::GameObservations,
) -> Result<(), EngineFault> {
    for observed in super::ward_triggers::observations(state, event) {
        let Some(stack) = state.objects().get(observed.stack) else {
            continue;
        };
        let Some(context) = state.active_or_enclosing_flow(stack.game) else {
            continue;
        };
        let query = RulesQuery::for_flow(state, context.address(), pack, rules)
            .map_err(|_| EngineFault::ZoneTriggerRegion)?;
        for target in observed.targets {
            let Some(obj) = query.object(target) else {
                continue;
            };
            let ObjectRole::Permanent(permanent) = &obj.role else {
                continue;
            };
            if permanent.phased_out {
                continue;
            }
            let controller = if !crate::state::verifying_memos()
                && query.has_static_free_battlefield()
            {
                Some(permanent.base_controller)
            } else {
                let current = query
                    .current_characteristics_shared(target)
                    .map_err(|_| EngineFault::Characteristics)?;
                if crate::state::verifying_memos() && query.has_static_free_battlefield() {
                    assert_eq!(
                        current.controller,
                        Some(permanent.base_controller),
                        "static-free targeting_history controller disagreed with full derivation"
                    );
                }
                current.controller
            };
            if controller != Some(observed.controller) {
                continue;
            }
            facts.push(
                stack.game,
                HistoryObservation {
                    flow: context.address().flow,
                    turn: context.flow().turn.turn,
                    kind: HistoryObservationKind::FriendlyTargeted {
                        object: ObjectReference::Live(target),
                    },
                },
            );
        }
    }
    Ok(())
}

/// Whether an ability that triggers the first time each turn has missed it:
/// the permanent was a target earlier in this turn.
pub(super) fn was_targeted_before(
    query: RulesQuery<'_>,
    target: ObjectId,
    condition: Option<&TriggerObservationCondition>,
) -> bool {
    condition == Some(&TriggerObservationCondition::FirstForObjectThisTurn)
        && super::happenings::happened(query, target, |known| {
            known == crate::state::Happening::Targeted
        })
}

/// Whether this is the first spell or ability of the source's controller that
/// targets the permanent in this turn (rule 603.2). Who controlled the
/// permanent at an earlier targeting does not matter. The compiler makes no
/// other ordinal than the first.
pub(super) fn matches(
    query: RulesQuery<'_>,
    target: ObjectId,
    controller: vizier_core::PlayerId,
    condition: Option<&TriggerObservationCondition>,
) -> bool {
    let Some(TriggerObservationCondition::FriendlyTargetOrdinal(ordinal)) = condition else {
        return condition.is_none();
    };
    // Trigger observation precedes recording this event's history marker.
    *ordinal == 1
        && !super::happenings::happened(query, target, |known| {
            known == crate::state::Happening::TargetedBy(controller)
        })
}
