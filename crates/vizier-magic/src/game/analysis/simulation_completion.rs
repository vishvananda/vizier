//! Typed horizon extensions over an independently admitted production position.

use super::HypotheticalPosition;
use crate::state::{CombatStage, PriorityState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationHorizonCompletion {
    ReversiblePayment,
    /// A paid creature spell is awaiting production resolution. A horizon must
    /// not value this protocol stage differently from its resolved permanent.
    StackResolution,
    /// An attack has been declared but its damage and state-based actions have
    /// not completed. Priority, mana, blocking and allocation choices stay legal.
    CombatDamage,
    /// Something is scheduled for this turn's end step or end of combat: a
    /// delayed trigger such as Celestial Sword's sacrifice, or the end-step
    /// trigger of a permanent that arrived this turn, such as Ball
    /// Lightning's. A position scored before it fires counts what it will
    /// take away.
    ScheduledEvent,
}

impl HypotheticalPosition {
    /// A tactical leaf may need production continuation before static scoring.
    /// This is a search hint, not a rules-legal shortcut or a promised result.
    /// Every legal choice still branches under the caller's node/work limits.
    #[must_use]
    pub fn horizon_completion(&self) -> Option<SimulationHorizonCompletion> {
        if self.requires_planning_completion() {
            return Some(SimulationHorizonCompletion::ReversiblePayment);
        }
        if !self.planning_certified || self.terminal().is_some() {
            return None;
        }
        let stack_pending = !self.engine.stack_objects().is_empty();
        let flow = self.engine.active_flow();
        let combat_pending = flow.combat.as_ref().is_some_and(|combat| {
            !combat.attackers.is_empty()
                && match combat.stage {
                    CombatStage::AttackersDeclared | CombatStage::BlockersDeclared => true,
                    CombatStage::Damage => {
                        !matches!(flow.priority, PriorityState::Window { .. }) || stack_pending
                    }
                    CombatStage::Beginning | CombatStage::Complete => false,
                }
        });
        if combat_pending {
            Some(SimulationHorizonCompletion::CombatDamage)
        } else if stack_pending {
            Some(SimulationHorizonCompletion::StackResolution)
        } else if self.event_scheduled_this_turn() {
            Some(SimulationHorizonCompletion::ScheduledEvent)
        } else {
            None
        }
    }

    /// Whether an event is due before this turn ends that a position scored
    /// now would not see. Only one-shot events count -- a delayed trigger,
    /// consumed when it fires, and the end-step trigger of a permanent its
    /// controller did not control when the turn began -- so a playout to
    /// them ends; a permanent's recurring end-step trigger is the
    /// evaluator's to price. Once the end step begins, what triggered is on
    /// the stack.
    fn event_scheduled_this_turn(&self) -> bool {
        use crate::game::schedule::{
            CATALOG_COMBAT_BLOCK_SCHEDULE, NEXT_END_STEP_SCHEDULE, UNTIL_END_OF_COMBAT_SCHEDULE,
        };
        use crate::state::{EffectKind, PhaseKind, ZoneKind};
        use vizier_content_magic::{TriggerEventKind, TriggerStep};
        let query = self.engine.rules_query();
        if query.active_flow().turn.phase == PhaseKind::Ending {
            return false;
        }
        let delayed = query.effects().any(|(_, effect)| {
            matches!(&effect.kind, EffectKind::DelayedTrigger(delayed)
                if [NEXT_END_STEP_SCHEDULE, UNTIL_END_OF_COMBAT_SCHEDULE, CATALOG_COMBAT_BLOCK_SCHEDULE]
                    .contains(&delayed.event_kind))
                && query.duration_active(&effect.duration)
        });
        if delayed {
            return true;
        }
        let catalog = self.engine.pack.catalog();
        query
            .objects_in(query.location(ZoneKind::Battlefield, None))
            .iter()
            .any(|object| {
                let Some(controller) = self.engine.controller(*object) else {
                    return false;
                };
                !query.continuously_controlled_since_turn_start(*object, controller)
                    && self
                        .engine
                        .current_characteristics_shared(*object)
                        .is_ok_and(|current| {
                            current.abilities.iter().any(|ability| {
                                catalog
                                    .ability(*ability)
                                    .and_then(|ability| ability.trigger.as_ref())
                                    .is_some_and(|trigger| {
                                        trigger.event == TriggerEventKind::StepOrPhase
                                            && trigger.step == Some(TriggerStep::End)
                                    })
                            })
                        })
            })
    }
}
