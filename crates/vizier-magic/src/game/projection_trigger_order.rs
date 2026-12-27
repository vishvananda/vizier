#![forbid(clippy::wildcard_enum_match_arm)]
use super::{MagicEngine, PlayerId, ViewerProjection};
use crate::state::ObjectReference;
use crate::{VisibleTriggerOrderCandidate, VisibleTriggerOrderDecision};

impl MagicEngine {
    #[cold]
    #[inline(never)]
    pub(super) fn project_trigger_order(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleTriggerOrderDecision> {
        let pending = self.pending_trigger_order_decision()?;
        if pending.authority != viewer {
            return None;
        }
        let query = self.rules_query();
        let candidates = query
            .active_flow()
            .pending_triggers
            .iter()
            .take(pending.candidates.len())
            .enumerate()
            .map(|(index, trigger)| {
                let crate::state::PendingTriggerOrigin::Card {
                    ability,
                    source: reference,
                    ..
                } = &trigger.origin
                else {
                    let crate::state::PendingTriggerOrigin::Inherent(kind) = trigger.origin else {
                        unreachable!()
                    };
                    return VisibleTriggerOrderCandidate {
                        id: u32::try_from(index + 1).expect("bounded trigger candidates"),
                        source: None,
                        ability: None,
                        rules_text: if projection.needs_rendered_text() {
                            crate::game::speed::visible_text(kind)
                        } else {
                            Vec::new()
                        },
                        rules_text_complete: projection.needs_rendered_text(),
                    };
                };
                let source = self.stack_ability_source(viewer, reference, projection);
                let emblem = self
                    .public_emblem_source(viewer, reference)
                    .map(|(object, _)| projection.handle(object));
                let (rules_text, rules_text_complete) = if projection.needs_rendered_text() {
                    source.as_ref().map_or((Vec::new(), false), |source| {
                        self.project_characteristic_rules_text(
                            source.state,
                            &source.characteristics,
                            Some(*ability),
                        )
                    })
                } else {
                    (Vec::new(), false)
                };
                VisibleTriggerOrderCandidate {
                    id: u32::try_from(index + 1).expect("bounded trigger candidates"),
                    source: match *reference {
                        ObjectReference::Live(object)
                            if query.object(object).is_some_and(|value| {
                                matches!(
                                    value.role,
                                    crate::state::ObjectRole::Permanent(_)
                                        | crate::state::ObjectRole::StackAbility(_)
                                        | crate::state::ObjectRole::Spell(_)
                                )
                            }) =>
                        {
                            source.as_ref().and_then(|source| source.handle)
                        }
                        ObjectReference::Live(_) => emblem,
                        ObjectReference::LastKnown(_) => None,
                    },
                    ability: Some(*ability),
                    rules_text,
                    rules_text_complete,
                }
            })
            .collect();
        Some(VisibleTriggerOrderDecision {
            id: pending.id,
            revision: pending.expected_revision,
            subject: pending.player,
            authority: pending.authority,
            candidates,
        })
    }
}
