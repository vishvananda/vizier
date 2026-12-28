//! Prepare cleanup and skipped-turn facts before evaluating untap choices.

use super::command::{BoundaryPlan, InitialMutation, TurnStartPlan};
use super::turn::ProspectiveTurn;
use super::{EngineFault, MagicEngine};
use crate::state::{
    Duration, MagicEventKind, MagicState, ObjectRole, PhaseKind, RuleTag, StepKind,
    ZoneChangeRequest,
};
use vizier_core::{ObjectId, PlayerId};

#[derive(Debug, Clone)]
pub(super) struct PreparedTurnAdvance {
    pub(super) before: Vec<MagicEventKind>,
    pub(super) cleanup: Vec<ZoneChangeRequest>,
    pub(super) between: Vec<MagicEventKind>,
    pub(super) untap_expirations: Vec<MagicEventKind>,
    pub(super) phasing: Vec<MagicEventKind>,
    pub(super) query_state: Option<Box<MagicState>>,
    pub(super) event_count: usize,
}

impl TurnStartPlan {
    /// Commit each previewed prefix at the same boundary, including the
    /// controller receipts read by the next phase's prepared object changes.
    pub(super) fn into_staging(
        self,
        active_player: PlayerId,
    ) -> (Vec<Vec<InitialMutation>>, Vec<InitialMutation>) {
        let mut groups = Vec::new();
        let needs_cleanup = has_cleanup_work(&self.before, &self.cleanup);
        // An added untap step has no cleanup transition before it.
        let mut prefix = Vec::new();
        if !self.before.is_empty() {
            prefix.push(InitialMutation::Events(self.before));
        }
        if !self.cleanup.is_empty() {
            prefix.push(InitialMutation::ZoneChanges(self.cleanup));
        }
        if needs_cleanup && !prefix.is_empty() {
            groups.push(std::mem::take(&mut prefix));
        }
        for events in [self.after_cleanup, self.untap_expirations, self.phasing] {
            if !events.is_empty() {
                prefix.push(InitialMutation::Events(events));
                groups.push(std::mem::take(&mut prefix));
            }
        }
        if self.turn_starts {
            prefix.push(InitialMutation::CaptureTurnStart(active_player));
        }
        prefix.push(InitialMutation::Events(self.after));
        (groups, prefix)
    }
}

fn has_cleanup_work(before: &[MagicEventKind], cleanup: &[ZoneChangeRequest]) -> bool {
    before.len() != 1 || !cleanup.is_empty()
}

impl MagicEngine {
    pub(super) fn prepare_turn_advance(
        &self,
        skipped_sources: &[ObjectId],
        cleanup: &[super::in_flight::ObjectGroupSelection],
    ) -> Result<PreparedTurnAdvance, EngineFault> {
        let turn = &self.active_flow().turn;
        let cleanup_turn =
            super::turn::with_part(turn, PhaseKind::Ending, Some(StepKind::Cleanup))?;
        let mut before = Vec::new();
        let transition = self.push_turn_transition(&mut before, turn.clone(), cleanup_turn);
        self.cleanup_turn_facts(&transition, &mut before);
        self.append_scheduled_boundary(&transition, &mut before)?;
        let cleanup = super::hand_size::cleanup_zone_changes(self, cleanup)?;
        // No state copy for an ordinary empty cleanup. The phase transition
        // alone changes none of the permanent or untap query facts below.
        let needs_cleanup = has_cleanup_work(&before, &cleanup);
        let mut query_state = if needs_cleanup {
            Some(Box::new(self.preview_rule_boundary(
                &self.state,
                RuleTag(25),
                BoundaryPlan {
                    before: before.clone(),
                    zone_change_batches: vec![cleanup.clone()],
                    ..BoundaryPlan::default()
                },
            )?))
        } else {
            None
        };
        let state = query_state.as_deref().unwrap_or(&self.state);
        let mut between = self.skipped_turn_events(state, skipped_sources)?;
        between.extend(super::day_night::turn_start(
            state,
            &self.pack,
            &self.characteristic_rules,
        )?);
        if !between.is_empty() {
            // Include the otherwise-elided cleanup transition so event sequence
            // offsets match the eventual command boundary exactly.
            let prefix = if needs_cleanup {
                Vec::new()
            } else {
                before.clone()
            };
            query_state = Some(Box::new(self.preview_rule_boundary(
                state,
                RuleTag(25),
                BoundaryPlan {
                    before: prefix,
                    after: between.clone(),
                    ..BoundaryPlan::default()
                },
            )?));
        }
        let event_count = self.advance_event_count(query_state.as_deref(), &before)?;
        Ok(PreparedTurnAdvance {
            before,
            cleanup,
            between,
            untap_expirations: Vec::new(),
            phasing: Vec::new(),
            query_state,
            event_count,
        })
    }

    pub(super) fn prepare_untap_advance(
        &self,
        advance: &mut PreparedTurnAdvance,
        player: PlayerId,
        skips_untap: bool,
    ) -> Result<(bool, super::turn::LiveStaticRestrictions), EngineFault> {
        use vizier_content_magic::StaticRestriction;

        let query =
            super::turn_queries::UntapQuery::new(self, advance.query_state.as_deref()).rules;
        let restrictions = query.live_static_restrictions()?;
        // A skipped untap step has no phasing and no untap (CR 500.11).
        if skips_untap
            || restrictions.iter().any(|restriction| {
                restriction.restriction == StaticRestriction::PlayersSkipUntapSteps
            })
        {
            return Ok((true, restrictions));
        }
        // The turn and its untap step have survived replacement. Resolve
        // deadlines against the current controllers before phasing begins.
        let expiring = if query.magic_state().effects().is_empty() {
            Vec::new()
        } else {
            query
                .effects()
                .filter_map(|(effect, value)| {
                    let Duration::UntilControllerUntap(crate::state::ObjectReference::Live(
                        object,
                    )) = value.duration
                    else {
                        return None;
                    };
                    (value.flow == Some(query.active_flow_id())
                        && query.controller(object) == Some(player))
                    .then(|| MagicEventKind::EffectRemoved {
                        effect,
                        before: Box::new(value.clone()),
                    })
                })
                .collect::<Vec<_>>()
        };
        let expired = !expiring.is_empty();
        self.preview_untap_prefix(advance, &expiring, RuleTag(25))?;
        advance.untap_expirations = expiring;

        let state = advance.query_state.as_deref().unwrap_or(&self.state);
        let phasing = if self.pack.has_phasing()
            || state.has_objects_with_designations()
            || !state.effects().is_empty()
        {
            super::phasing_keyword::untap_mutations(self, state, player)?
        } else {
            Vec::new()
        };
        self.preview_untap_prefix(advance, &phasing, super::phasing::PHASING_RULE)?;
        let restrictions = if expired || !phasing.is_empty() {
            super::turn_queries::UntapQuery::new(self, advance.query_state.as_deref())
                .rules
                .live_static_restrictions()?
        } else {
            restrictions
        };
        advance.phasing = phasing;
        advance.event_count =
            self.advance_event_count(advance.query_state.as_deref(), &advance.before)?;
        Ok((false, restrictions))
    }

    fn preview_untap_prefix(
        &self,
        advance: &mut PreparedTurnAdvance,
        events: &[MagicEventKind],
        rule: RuleTag,
    ) -> Result<(), EngineFault> {
        if events.is_empty() {
            return Ok(());
        }
        let (state, before) = advance.query_state.as_deref().map_or_else(
            || (&self.state, advance.before.clone()),
            |state| (state, Vec::new()),
        );
        advance.query_state = Some(Box::new(self.preview_rule_boundary(
            state,
            rule,
            BoundaryPlan {
                before,
                after: events.to_vec(),
                ..BoundaryPlan::default()
            },
        )?));
        Ok(())
    }

    fn advance_event_count(
        &self,
        preview: Option<&MagicState>,
        before: &[MagicEventKind],
    ) -> Result<usize, EngineFault> {
        let Some(state) = preview else {
            return Ok(before.len());
        };
        state
            .next_event
            .0
            .checked_sub(self.state.next_event.0)
            .and_then(|count| usize::try_from(count).ok())
            .ok_or(EngineFault::TurnOverflow)
    }

    fn departed_turn_expirations(
        &self,
        state: &crate::state::MagicState,
        turn: &ProspectiveTurn,
    ) -> Vec<MagicEventKind> {
        if state.effects().is_empty() {
            return Vec::new();
        }
        state
            .active_effects()
            .filter(|(_, effect)| match effect.duration {
                Duration::UntilNextTurn {
                    game,
                    flow,
                    player,
                    created_during,
                }
                | Duration::DuringNextTurn {
                    game,
                    flow,
                    player,
                    created_during,
                }
                | Duration::UntilNextStep {
                    game,
                    flow,
                    player,
                    created_during,
                    ..
                } => {
                    game == self.state.active_game_id()
                        && flow == self.active_flow_id()
                        && created_during <= self.active_flow().turn.turn
                        && turn.departed_turns.contains(&player)
                }
                Duration::WhileSource(_) => {
                    effect.game == self.state.active_game_id()
                        && effect.flow == Some(self.active_flow_id())
                        && effect.next_untap_subject().is_some_and(|(_, player)| {
                            player.is_some_and(|player| turn.departed_turns.contains(&player))
                        })
                }
                _ => false,
            })
            .map(|(effect, before)| MagicEventKind::EffectRemoved {
                effect,
                before: Box::new(before.clone()),
            })
            .collect()
    }

    fn skipped_turn_events(
        &self,
        state: &MagicState,
        skipped_sources: &[ObjectId],
    ) -> Result<Vec<MagicEventKind>, EngineFault> {
        let mut events = Vec::new();
        let mut expired = std::collections::BTreeSet::new();
        for occurrence in 0..=skipped_sources.len() {
            let prospective = self.prospective_turn(occurrence)?;
            for event in self.departed_turn_expirations(state, &prospective) {
                if let MagicEventKind::EffectRemoved { effect, .. } = &event
                    && expired.insert(*effect)
                {
                    events.push(event);
                }
            }
            let Some(source) = skipped_sources.get(occurrence) else {
                break;
            };
            let Some(ObjectRole::Permanent(before)) =
                state.objects().get(*source).map(|object| &object.role)
            else {
                return Err(EngineFault::InvalidInFlightSource);
            };
            if !before.tapped {
                return Err(EngineFault::InvalidInFlightSource);
            }
            let mut after = before.clone();
            after.set_tapped(false, state.next_timestamp);
            events.push(MagicEventKind::PermanentChanged {
                object: *source,
                before: before.clone(),
                after,
                tapped_by: None,
            });
        }
        if !state.effects().is_empty() {
            super::copy_effect::end_layers(state, &mut events, 0);
        }
        Ok(events)
    }
}
