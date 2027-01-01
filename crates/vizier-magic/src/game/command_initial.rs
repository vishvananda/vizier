//! Ordered staging of the initial mutations in one command boundary.

use std::collections::VecDeque;

use super::created_together::Creations;
use super::{
    BoundaryContext, BoundaryPlan, CauseRef, CommittedEvent, ConditionalZoneMoveFollowup,
    ConditionalZoneMovePlan, EngineFault, EventTransaction, InitialMutation, InitialPlan,
    ManaActivationObservation, StagedInitial, stage_boundary_events,
    stage_boundary_events_with_buffer, stage_draw, stage_random_discard, stage_zone_changes,
    stage_zone_changes_with_attachment,
};
use crate::game::query_environment::RulesEnvironment;
use crate::state::{MagicEventKind, RulesSource, ZoneChangeRequest};

#[path = "command_initial_activation.rs"]
mod activation;
#[path = "named_library_consultation.rs"]
mod consultation;
#[path = "command_initial_exile_return.rs"]
mod exile_return;
#[path = "command_initial_meld.rs"]
mod meld;
#[path = "command_initial_reveal.rs"]
mod reveal;
#[path = "command_reveal_continuity.rs"]
mod reveal_continuity;

impl super::MagicEngine {
    /// Advance a payment quote without running state-based actions or exposing
    /// its intermediate state. A caller reuses the same scratch state and
    /// charges each source against a single journal budget.
    pub(in crate::game) fn stage_payment_quote(
        &self,
        transaction: &mut EventTransaction<'_>,
        plan: BoundaryPlan,
    ) -> Result<(), EngineFault> {
        let query = self.query_environment().query(transaction.state());
        let plan = if !transaction.state().effects().is_empty()
            || self.pack.has_life_replacement()
            || self.pack.has_lifelink()
        {
            crate::game::life_replacement::plan(query, plan)?
        } else {
            plan
        };
        let rule = crate::state::RuleTag(605);
        stage_initial_mutations(
            transaction,
            self.query_environment(),
            &mut Vec::new(),
            RulesSource::Rule(rule),
            CauseRef::Rule(rule),
            initial_mutations(plan).mutations,
            &[],
        )?;
        Ok(())
    }

    pub(in crate::game) fn commit_opening_hand(
        &mut self,
        meta: super::MagicCommandMeta,
        source: RulesSource,
        mutations: Vec<MagicEventKind>,
    ) -> super::MagicOutcome {
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        let progress = match super::run_state_based_transaction(
            &mut self.state,
            RulesEnvironment::new(
                &self.pack,
                &self.characteristic_rules,
                self.cost_query_regions.as_deref(),
            ),
            super::BoundaryTransactionPlan {
                meta,
                source,
                initial_prefixes: Vec::new(),
                initial: InitialPlan {
                    lifelink: Vec::new(),
                    mutations: vec![
                        InitialMutation::Events(mutations),
                        InitialMutation::CompleteOpeningRound,
                    ],
                    mana_activations: Vec::new(),
                },
                priority_holder: None,
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
            },
        ) {
            Ok(progress) => progress,
            Err(error) => return super::faulted(error),
        };
        self.finish_boundary_progress(meta, base_revision, progress)
    }

    /// Stages a prefix through the normal proposal and reducer path without
    /// publishing it, advancing priority, or performing state-based actions.
    pub(in crate::game) fn preview_boundary_prefix(
        &self,
        meta: super::MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
    ) -> Result<crate::state::MagicState, EngineFault> {
        self.preview_boundary_prefix_events(meta, source, plan)
            .map(|(state, _)| state)
    }

    pub(in crate::game) fn preview_boundary_prefix_events(
        &self,
        meta: super::MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
    ) -> Result<(crate::state::MagicState, Vec<CommittedEvent>), EngineFault> {
        let plan = if self.needs_life_replacement(&plan) {
            crate::game::life_replacement::plan(self, plan)?
        } else {
            plan
        };
        let initial = initial_mutations(plan);
        self.preview_initial_mutations(
            &self.state,
            source,
            CauseRef::Command(meta.command_id),
            initial.mutations,
        )
    }

    /// A terminal cost quote has no continuation to yield. Bound its journal
    /// explicitly and return None on capacity exhaustion; domain faults remain
    /// faults. Production transactions retain undo entries for this bound even
    /// when the caller is a disposable search engine.
    pub(in crate::game) fn preview_bounded_boundary_prefix(
        &self,
        meta: super::MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
        maximum_entries: usize,
    ) -> Result<Option<(crate::state::MagicState, usize)>, EngineFault> {
        let plan = if self.needs_life_replacement(&plan) {
            crate::game::life_replacement::plan(self, plan)?
        } else {
            plan
        };
        let initial = initial_mutations(plan);
        let mut state = self.state.clone();
        let mut transaction = EventTransaction::new_production(&mut state, maximum_entries);
        let staged = stage_initial_mutations(
            &mut transaction,
            self.query_environment(),
            &mut Vec::new(),
            source,
            CauseRef::Command(meta.command_id),
            initial.mutations,
            &initial.mana_activations,
        );
        if transaction.capacity_exceeded() {
            return Ok(None);
        }
        staged?;
        let work_used = transaction.journal_entries();
        transaction.persist_slice();
        Ok(Some((state, work_used)))
    }

    pub(in crate::game) fn preview_rule_boundary(
        &self,
        state: &crate::state::MagicState,
        rule: crate::state::RuleTag,
        plan: BoundaryPlan,
    ) -> Result<crate::state::MagicState, EngineFault> {
        self.preview_initial_mutations(
            state,
            RulesSource::Rule(rule),
            CauseRef::Rule(rule),
            initial_mutations(plan).mutations,
        )
        .map(|(state, _)| state)
    }

    pub(in crate::game) fn preview_initial_mutations(
        &self,
        state: &crate::state::MagicState,
        source: RulesSource,
        cause: CauseRef,
        initial: Vec<InitialMutation>,
    ) -> Result<(crate::state::MagicState, Vec<CommittedEvent>), EngineFault> {
        self.preview_with_trigger_status(state, source, cause, initial)
            .map(|(state, events, _)| (state, events))
    }

    /// Whether an ability would trigger or a state-based action would be
    /// performed after `plan` (rule 514.3a).
    pub(in crate::game) fn rule_boundary_would_act(
        &self,
        rule: crate::state::RuleTag,
        plan: BoundaryPlan,
    ) -> Result<bool, EngineFault> {
        let (state, _, observed) = self.preview_with_trigger_status(
            &self.state,
            RulesSource::Rule(rule),
            CauseRef::Rule(rule),
            initial_mutations(plan).mutations,
        )?;
        Ok(observed
            || crate::game::state_based::would_act(
                &state,
                self.query_environment(),
                self.execution_mode == crate::game::ExecutionMode::Checked,
            )?)
    }

    fn preview_with_trigger_status(
        &self,
        state: &crate::state::MagicState,
        source: RulesSource,
        cause: CauseRef,
        initial: Vec<InitialMutation>,
    ) -> Result<(crate::state::MagicState, Vec<CommittedEvent>, bool), EngineFault> {
        let mut state = state.clone();
        let mut transaction = super::boundary_work::transaction(
            &mut state,
            super::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
            self.execution_mode,
        );
        let mut observed_triggers = Vec::new();
        let staged = stage_initial_mutations(
            &mut transaction,
            self.query_environment(),
            &mut observed_triggers,
            source,
            cause,
            initial,
            &[],
        )?;
        transaction.persist_slice();
        Ok((state, staged.events, !observed_triggers.is_empty()))
    }
}

pub(in crate::game) fn initial_mutations(plan: BoundaryPlan) -> InitialPlan {
    let mana_activations = plan.mana_activations;
    let lifelink = plan.lifelink.unwrap_or_default();
    let mut reveal_batches = reveal_continuity::Batches::new(
        plan.reveal_grants,
        [&plan.before, &plan.middle, &plan.post_middle, &plan.after],
    );
    let mut initial = plan.payment_prefix;
    reveal_batches.append(&mut initial, plan.before);
    initial.extend(
        plan.before_zone_change_batches
            .into_iter()
            .filter(|requests| !requests.is_empty())
            .map(InitialMutation::ZoneChanges),
    );
    reveal_batches.append(&mut initial, plan.middle);
    initial.extend(
        plan.middle_zone_change_batches
            .into_iter()
            .filter(|requests| !requests.is_empty())
            .map(InitialMutation::ZoneChanges),
    );
    reveal_batches.append(&mut initial, plan.post_middle);
    initial.extend(
        plan.conditional_zone_moves
            .into_iter()
            .map(InitialMutation::ConditionalZoneMove),
    );
    initial.extend(plan.library_edits.into_iter().map(InitialMutation::Library));
    // The replacement planner binds random selections to the current hand.
    // Consume them before subsequent draws add new candidates to that hand.
    initial.extend(
        plan.random_discards
            .into_iter()
            .map(InitialMutation::RandomDiscard),
    );
    if plan.ordered_draws.is_empty() {
        initial.extend(plan.draws.into_iter().map(InitialMutation::Draw));
    } else {
        debug_assert!(plan.draws.is_empty());
        initial.extend(plan.ordered_draws);
    }
    initial.extend(
        plan.zone_change_batches
            .into_iter()
            .filter(|requests| !requests.is_empty())
            .map(InitialMutation::ZoneChanges),
    );
    initial.extend(
        plan.post_zone_change_library_edits
            .into_iter()
            .map(InitialMutation::Library),
    );
    reveal_batches.append(&mut initial, plan.after);
    InitialPlan {
        lifelink,
        mutations: initial,
        mana_activations,
    }
}

pub(super) fn stage_initial_mutations(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    observed_triggers: &mut Vec<crate::game::triggers::ObservedTrigger>,
    source: RulesSource,
    cause: CauseRef,
    initial: Vec<InitialMutation>,
    mana_activations: &[ManaActivationObservation],
) -> Result<StagedInitial, EngineFault> {
    stage_initial_mutations_with_buffer(
        transaction,
        queries,
        observed_triggers,
        source,
        cause,
        initial,
        Vec::new(),
        Vec::new(),
        mana_activations,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "each argument is one part of the staged command"
)]
pub(super) fn stage_initial_mutations_with_buffer(
    transaction: &mut EventTransaction<'_>,
    queries: RulesEnvironment<'_>,
    observed_triggers: &mut Vec<crate::game::triggers::ObservedTrigger>,
    source: RulesSource,
    cause: CauseRef,
    initial: Vec<InitialMutation>,
    mut events: Vec<CommittedEvent>,
    lifelink: Vec<crate::game::damage_life_gain::PlannedLifelink>,
    mana_activations: &[ManaActivationObservation],
) -> Result<StagedInitial, EngineFault> {
    debug_assert!(events.is_empty());
    let mut context = initial_context(
        queries,
        observed_triggers,
        source,
        planned_player_designations(&initial),
    );
    context.lifelink = lifelink;
    context.tap_payers = tap_payers(mana_activations);
    let mut cause = cause;
    let mut parent = match cause {
        CauseRef::Event(event) => Some(event),
        _ => None,
    };
    let mut turn_start = None;
    let mut priority_holder = None;
    let mut turn_start_marker_seen = false;
    let mut initial = VecDeque::from(initial);
    let mut disclosed = Vec::new();
    while let Some(mutation) = initial.pop_front() {
        if !matches!(
            &mutation,
            InitialMutation::RevealKnowledge(_) | InitialMutation::ZoneChanges(_)
        ) {
            disclosed.clear();
        }
        let mut staged = match mutation {
            InitialMutation::RevealKnowledge(mutations) => {
                reveal_continuity::record(
                    transaction.state(),
                    context.queries,
                    &mut disclosed,
                    &mutations,
                )?;
                stage_boundary_events_with_buffer(
                    transaction,
                    &mut context,
                    cause,
                    parent,
                    mutations,
                    std::mem::take(&mut events),
                    None,
                )?
            }
            InitialMutation::Events(mut mutations) => {
                rebind_moved_objects(
                    &mut mutations,
                    &events,
                    context.queries,
                    transaction.state(),
                );
                stage_boundary_events_with_buffer(
                    transaction,
                    &mut context,
                    cause,
                    parent,
                    mutations,
                    std::mem::take(&mut events),
                    None,
                )?
            }

            InitialMutation::Library(instruction) => super::random_regions::stage_library_edit(
                transaction,
                &mut context,
                cause,
                parent,
                &instruction,
            )?,
            InitialMutation::Draw(instruction) => {
                stage_draw(transaction, &mut context, cause, parent, instruction)?
            }
            reveal @ (InitialMutation::MiracleReveal(_) | InitialMutation::Reveal(_)) => {
                reveal::stage(transaction, &mut context, cause, parent, &reveal)?
            }
            InitialMutation::RandomDiscard(instruction) => {
                let staged =
                    stage_random_discard(transaction, &mut context, cause, parent, &instruction)?;
                if instruction.cause == crate::state::DiscardCause::Cost && instruction.count == 1 {
                    crate::game::random_discard::payment::record(
                        context.queries.query(transaction.state()),
                        &instruction,
                        &staged,
                        &mut initial,
                    );
                }
                staged
            }
            InitialMutation::ZoneChanges(requests) => {
                let disclosed = std::mem::take(&mut disclosed);
                // Only the payment window of this activation qualifies. A later
                // exile with that ability on the stack has no such context.
                context.queries.craft_activator =
                    activation::craft_payer(context.queries.pack, initial.back());
                let mut staged =
                    stage_zone_changes(transaction, &mut context, cause, parent, &requests)?;
                context.queries.craft_activator = None;
                reveal_continuity::follow(transaction, &mut context, &mut staged, &disclosed)?;
                staged
            }
            InitialMutation::ConditionalZoneMove(plan) => stage_conditional_zone_move(
                transaction,
                &mut context,
                cause,
                parent,
                plan,
                &mut initial,
            )?,
            InitialMutation::ReleaseLinkedExiles { source, actor } => stage_release_linked_exiles(
                transaction,
                &mut context,
                cause,
                parent,
                source,
                actor,
            )?,
            InitialMutation::ReturnTransformed { target, controller } => {
                exile_return::stage(transaction, &mut context, cause, parent, target, controller)?
            }
            InitialMutation::EnterAttacking { target, entry } => {
                stage_enter_attacking(transaction, &mut context, cause, parent, target, &entry)?
            }
            InitialMutation::ApplyMovedObjectEffects {
                target,
                continuous_effect,
                replacement_effect,
                ability,
                source,
                controller,
                program,
                counter_change,
                unearth,
                suspect,
                haste_effect,
                schedule_effect,
                keyword_until_next_turn,
            } => stage_moved_object_effects(
                transaction,
                &mut context,
                cause,
                parent,
                &super::super::zone_move_followups::MovedObjectEffectContext {
                    target,
                    continuous_effect,
                    replacement_effect,
                    ability,
                    source,
                    controller,
                    program,
                    counter_change,
                    unearth,
                    suspect,
                    haste_effect,
                    schedule_effect,
                    keyword_until_next_turn,
                },
            )?,
            InitialMutation::CaptureTurnStart(player) => {
                if turn_start_marker_seen {
                    return Err(EngineFault::UnsupportedTurnBoundary);
                }
                turn_start_marker_seen = true;
                if crate::game::turn::requires_turn_start_capture(transaction.state(), context.pack)
                {
                    turn_start = Some((
                        player,
                        crate::game::turn::untapped_land_count(
                            transaction.state(),
                            context.pack,
                            context.rules,
                            player,
                        )?,
                    ));
                }
                Vec::new()
            }
            InitialMutation::CompleteOpeningRound => {
                let (staged, holder) =
                    stage_opening_round(transaction, &mut context, cause, parent)?;
                priority_holder = holder;
                staged
            }
        };
        let Some(last) = staged.last().map(|event| event.sequence) else {
            continue;
        };
        cause = CauseRef::Event(last);
        parent = Some(last);
        // Event batches take and extend the prefix; other mutations return a
        // new batch. Transfer the buffer when no separate prefix remains.
        if events.is_empty() {
            events = staged;
        } else {
            events.append(&mut staged);
        }
    }
    // The life losses that wait are recorded under a rule of their own.
    let source = context.source.clone();
    let staged = finish_initial(
        transaction,
        &mut context,
        cause,
        parent,
        StagedInitial {
            events,
            turn_start,
            priority_holder,
        },
    )?;
    super::super::turn_end::drop_earlier_triggers(
        context.queries.query(transaction.state()),
        &source,
        &staged.events,
        context.observed_triggers,
    );
    Ok(staged)
}

/// Resolve references to earlier moves in this plan, after replacements.
fn rebind_moved_objects(
    mutations: &mut [MagicEventKind],
    events: &[CommittedEvent],
    queries: RulesEnvironment<'_>,
    state: &crate::state::MagicState,
) {
    for mutation in mutations {
        if let MagicEventKind::ObjectCreated { object, .. } = mutation
            && let crate::state::Representation::CardLike(card) = &mut object.representation
            && let Some(copy) = &mut card.copy
        {
            super::super::entry_payment::rebind_copy(copy, events.iter().map(|event| &event.kind));
        } else if let MagicEventKind::KeywordActionPerformed {
            action: crate::state::PerformedKeywordAction::ManifestDread,
            player,
            object,
            other,
            ..
        } = mutation
            && (object.is_some() || other.is_some())
        {
            // Rule 701.62. Keep just this participant's graveyard arrivals.
            // Never commit a library identity, its position or a face-down
            // successor. An empty group still completes the action.
            let graveyard = queries
                .query(state)
                .location(crate::state::ZoneKind::Graveyard, Some(*player));
            let mut arrivals = [object.take(), other.take()]
                .into_iter()
                .flatten()
                .filter_map(|card| move_successor(events, card, Some(graveyard)));
            *object = arrivals.next();
            *other = arrivals.next();
        }
    }
}

#[cold]
#[inline(never)]
fn stage_release_linked_exiles(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    source: vizier_core::ObjectId,
    actor: vizier_core::PlayerId,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let requests =
        super::super::linked_exile::retained_return_requests(transaction.state(), source, actor)?;
    let mut staged = if requests.is_empty() {
        Vec::new()
    } else {
        stage_zone_changes(transaction, context, cause, parent, &requests)?
    };
    let cleanup_cause = staged
        .last()
        .map_or(cause, |event| CauseRef::Event(event.sequence));
    let cleanup_parent = staged.last().map_or(parent, |event| Some(event.sequence));
    let removals =
        super::super::linked_exile::retained_removal_mutations(transaction.state(), source);
    staged.extend(stage_boundary_events(
        transaction,
        context,
        cleanup_cause,
        cleanup_parent,
        removals,
    )?);
    Ok(staged)
}

#[cold]
#[inline(never)]
fn stage_moved_object_effects(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    effect_context: &super::super::zone_move_followups::MovedObjectEffectContext,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mutations = super::super::zone_move_followups::stage_effects(
        transaction.state(),
        context.queries,
        effect_context,
    )?;
    stage_boundary_events(transaction, context, cause, parent, mutations)
}

#[cold]
#[inline(never)]
fn stage_conditional_zone_move(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    plan: ConditionalZoneMovePlan,
    initial: &mut VecDeque<InitialMutation>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let events = match plan {
        plan @ ConditionalZoneMovePlan::Meld { .. } => {
            meld::stage(transaction, context, cause, parent, &plan)?
        }
        ConditionalZoneMovePlan::Single { request, then } => {
            let query = context.queries.query(transaction.state());
            // An owner's valid ante attempt pays an "if you do" cost even
            // if a replacement changes the move. These followups read the
            // resulting payment, and do not bind the arrival as a target.
            let paid_ante = matches!(
                &request.destination,
                crate::state::ZoneDestination::Move { location, .. }
                    if Some(*location) == query.optional_location(crate::state::ZoneKind::Ante, None)
            ) && then.iter().all(|followup| {
                matches!(
                    followup,
                    ConditionalZoneMoveFollowup::ZoneChanges(_)
                        | ConditionalZoneMoveFollowup::Draw(_)
                )
            });
            let accept_any_destination = then.iter().any(|followup| {
                matches!(
                    followup,
                    ConditionalZoneMoveFollowup::ReleaseLinkedExiles { .. }
                )
            });
            let staged = stage_zone_changes(
                transaction,
                context,
                cause,
                parent,
                std::slice::from_ref(&request),
            )?;
            if let Some(successor) =
                conditional_zone_move_successor(&staged, &request, accept_any_destination)
                    .or_else(|| paid_ante.then_some(request.object))
            {
                for mutation in conditional_zone_move_followups(then, successor)
                    .into_iter()
                    .rev()
                {
                    initial.push_front(mutation);
                }
            }
            staged
        }
        ConditionalZoneMovePlan::BatchWithDraws { requests } => stage_zone_move_batch_with_draws(
            transaction,
            context,
            cause,
            parent,
            requests,
            initial,
        )?,
        ConditionalZoneMovePlan::AuraReanimation { request, binding } => {
            let (events, arrival) = if let Some(request) = request {
                let events = stage_zone_changes(
                    transaction,
                    context,
                    cause,
                    parent,
                    std::slice::from_ref(&request),
                )?;
                let arrival = conditional_zone_move_successor(&events, &request, false);
                (events, arrival)
            } else {
                (Vec::new(), None)
            };
            super::super::aura_reanimation::finish_arrival(
                transaction,
                context,
                cause,
                parent,
                events,
                arrival,
                &binding,
            )?
        }
        ConditionalZoneMovePlan::AttachOnEntry { request, host } => {
            stage_zone_changes_with_attachment(
                transaction,
                context,
                cause,
                parent,
                std::slice::from_ref(&request),
                Some((request.object, &host)),
            )?
        }
        ConditionalZoneMovePlan::BatchWithControlLoss { requests, watcher } => {
            stage_zone_move_batch_with_control_loss(
                transaction,
                context,
                cause,
                parent,
                &requests,
                watcher,
            )?
        }
        ConditionalZoneMovePlan::ConsultLibrary {
            player,
            name,
            initial_exile,
        } => consultation::stage(
            transaction,
            context,
            cause,
            parent,
            &consultation::Reading {
                player,
                name,
                initial_exile,
            },
        )?,
        ConditionalZoneMovePlan::NoteLinkedExilePayment { note, exile } => {
            let mut staged = Vec::new();
            let mut arrived = None;
            if let Some((request, permission)) = exile {
                let exile = context
                    .queries
                    .query(transaction.state())
                    .location(crate::state::ZoneKind::Exile, None);
                if !matches!(&request.destination, crate::state::ZoneDestination::Move { location, .. } if *location == exile)
                {
                    return Err(EngineFault::ZoneChange);
                }
                staged = stage_zone_changes(
                    transaction,
                    context,
                    cause,
                    parent,
                    std::slice::from_ref(&request),
                )?;
                arrived = conditional_zone_move_successor(&staged, &request, false)
                    .map(|object| (object, permission));
            }
            let cause = staged
                .last()
                .map_or(cause, |event| CauseRef::Event(event.sequence));
            let parent = staged.last().map_or(parent, |event| Some(event.sequence));
            let mutations = super::super::linked_exile_mana::finish_note(
                context.queries.query(transaction.state()),
                *note,
                arrived,
            )?;
            staged.extend(stage_boundary_events(
                transaction,
                context,
                cause,
                parent,
                mutations,
            )?);
            staged
        }
    };
    Ok(events)
}

fn finish_initial(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    mut initial: StagedInitial,
) -> Result<StagedInitial, EngineFault> {
    flush_life_losses(transaction, context, cause, parent, &mut initial.events)?;
    super::boundary_work::flush_control_changes_after_events(
        transaction,
        context,
        cause,
        parent,
        &mut initial.events,
    )?;
    Ok(initial)
}

/// The source of each mana activation and the permanent that its cost chose,
/// which a cost such as that of Springleaf Drum taps.
fn tap_payers(
    mana_activations: &[ManaActivationObservation],
) -> Vec<(vizier_core::ObjectId, usize)> {
    mana_activations
        .iter()
        .zip(1..)
        .flat_map(|(observed, number)| {
            [
                Some(observed.activation.source),
                observed.activation.sacrifice,
            ]
            .into_iter()
            .flatten()
            .map(move |payer| (payer, number))
        })
        .collect()
}

fn initial_context<'a>(
    queries: RulesEnvironment<'a>,
    observed_triggers: &'a mut Vec<crate::game::triggers::ObservedTrigger>,
    source: RulesSource,
    planned_designations: bool,
) -> BoundaryContext<'a> {
    BoundaryContext {
        opened_draw_step: None,
        creations: Creations::default(),
        pack: queries.pack,
        rules: queries.rules,
        queries,
        observed_triggers,
        source,
        deferred_life_losses: planned_designations.then(Vec::new),
        control_changes: Some(crate::game::control_continuity::Pending::new()),
        lifelink: Vec::new(),
        tap_payers: Vec::new(),
    }
}

fn stage_opening_round(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
) -> Result<(Vec<CommittedEvent>, Option<vizier_core::PlayerId>), EngineFault> {
    let round =
        crate::game::mulligan::complete_round(transaction.state(), context.pack, context.rules)?;
    let events = if round.events.is_empty() {
        Vec::new()
    } else {
        stage_boundary_events(transaction, context, cause, parent, round.events)?
    };
    Ok((events, round.priority_holder))
}

/// Only precomputed designation snapshots need to hold observer writes back.
/// Resolution segments without them record losses immediately, so work slicing
/// cannot move a history event across later effects.
fn planned_player_designations(initial: &[InitialMutation]) -> bool {
    initial.iter().any(|mutation| {
        matches!(mutation, InitialMutation::Events(events) if events.iter().any(|event| {
            matches!(event, MagicEventKind::PlayerDesignationsChanged { .. })
        }))
    })
}

fn flush_life_losses(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    mut cause: CauseRef,
    mut parent: Option<vizier_core::EventSeq>,
    events: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    // Costs and activation history were planned together. Write observed life
    // loss afterward, against their committed designation set, so neither
    // history overwrites the other and every occurrence remains unique.
    context.source = RulesSource::Rule(crate::game::spectacle::RULE);
    for loss in context.deferred_life_losses.take().unwrap_or_default() {
        if let Some(marker) = crate::game::spectacle::grant(transaction.state(), loss) {
            let mut staged =
                stage_boundary_events(transaction, context, cause, parent, vec![marker])?;
            if let Some(last) = staged.last() {
                cause = CauseRef::Event(last.sequence);
                parent = Some(last.sequence);
            }
            events.append(&mut staged);
        }
    }
    Ok(())
}

pub(in crate::game) fn conditional_zone_move_successor(
    events: &[CommittedEvent],
    request: &ZoneChangeRequest,
    accept_any_destination: bool,
) -> Option<vizier_core::ObjectId> {
    let crate::state::ZoneDestination::Move { location, .. } = &request.destination else {
        return None;
    };
    move_successor(
        events,
        request.object,
        (!accept_any_destination).then_some(*location),
    )
}

fn move_successor(
    events: &[CommittedEvent],
    object: vizier_core::ObjectId,
    destination: Option<crate::state::ObjectLocation>,
) -> Option<vizier_core::ObjectId> {
    events.iter().find_map(|event| {
        let MagicEventKind::ZoneChanged(batch) = &event.kind else {
            return None;
        };
        batch.transitions.iter().find_map(|transition| {
            if transition.old_object != object {
                return None;
            }
            transition
                .successors
                .iter()
                .find(|successor| destination.is_none_or(|zone| successor.to.location == zone))
                .map(|successor| successor.object.id)
        })
    })
}

fn conditional_zone_move_followups(
    followups: Vec<ConditionalZoneMoveFollowup>,
    target: vizier_core::ObjectId,
) -> Vec<InitialMutation> {
    followups
        .into_iter()
        .filter_map(|followup| match followup {
            ConditionalZoneMoveFollowup::EnterAttacking(entry)
            | ConditionalZoneMoveFollowup::EnterAttackingChosen(entry) => {
                Some(InitialMutation::EnterAttacking { target, entry })
            }
            ConditionalZoneMoveFollowup::ReturnTransformed { controller } => {
                Some(InitialMutation::ReturnTransformed { target, controller })
            }
            ConditionalZoneMoveFollowup::ZoneChanges(requests) if requests.is_empty() => None,
            ConditionalZoneMoveFollowup::ZoneChanges(requests) => {
                Some(InitialMutation::ZoneChanges(requests))
            }
            ConditionalZoneMoveFollowup::Draw(instruction) => {
                Some(InitialMutation::Draw(instruction))
            }
            ConditionalZoneMoveFollowup::ReleaseLinkedExiles { source, actor } => {
                Some(InitialMutation::ReleaseLinkedExiles { source, actor })
            }
            ConditionalZoneMoveFollowup::ApplyMovedObjectEffects {
                continuous_effect,
                replacement_effect,
                ability,
                source,
                controller,
                program,
                counter_change,
                unearth,
                suspect,
                haste_effect,
                schedule_effect,
                keyword_until_next_turn,
            } => Some(InitialMutation::ApplyMovedObjectEffects {
                target,
                continuous_effect,
                replacement_effect,
                ability,
                source,
                controller,
                program,
                counter_change,
                unearth,
                suspect,
                haste_effect,
                schedule_effect,
                keyword_until_next_turn,
            }),
        })
        .collect()
}

fn stage_zone_move_batch_with_draws(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    requests: Vec<(ZoneChangeRequest, super::super::draw::DrawInstruction)>,
    initial: &mut VecDeque<InitialMutation>,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let zone_changes = requests
        .iter()
        .map(|(request, _)| request.clone())
        .collect::<Vec<_>>();
    let staged = stage_zone_changes(transaction, context, cause, parent, &zone_changes)?;
    let draws = requests.into_iter().filter_map(|(request, instruction)| {
        conditional_zone_move_successor(&staged, &request, false)
            .is_some()
            .then_some(InitialMutation::Draw(instruction))
    });
    for draw in draws.collect::<Vec<_>>().into_iter().rev() {
        initial.push_front(draw);
    }
    Ok(staged)
}

fn stage_zone_move_batch_with_control_loss(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    requests: &[ZoneChangeRequest],
    watcher: crate::state::ArrivalControlLoss,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    use crate::game::schedule::{self, DelayedTriggerSpec};
    use crate::state::{Duration, ObjectReference, TypedValue};

    let mut staged = stage_zone_changes(transaction, context, cause, parent, requests)?;
    let captured = requests
        .iter()
        .filter_map(|request| conditional_zone_move_successor(&staged, request, false))
        .map(|arrival| TypedValue::Object(ObjectReference::Live(arrival)))
        .collect::<Vec<_>>();
    if captured.is_empty() || matches!(watcher.source, ObjectReference::LastKnown(_)) {
        return Ok(staged);
    }
    let query = RulesEnvironment::new(context.pack, context.rules, None).query(transaction.state());
    let event = schedule::effect_event(
        query,
        watcher.effect,
        DelayedTriggerSpec {
            source: watcher.source,
            controller: watcher.controller,
            program: watcher.program,
            ability: watcher.ability,
            event_kind: schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE,
            captured,
            cancellation_cost: None,
            duration: Duration::Permanent,
        },
    );
    let sequence = staged
        .last()
        .ok_or(EngineFault::EmptyEventTransaction)?
        .sequence;
    staged.extend(stage_boundary_events(
        transaction,
        context,
        CauseRef::Event(sequence),
        Some(sequence),
        vec![event],
    )?);
    Ok(staged)
}

#[cold]
#[inline(never)]
fn stage_enter_attacking(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<vizier_core::EventSeq>,
    target: vizier_core::ObjectId,
    entry: &crate::state::AttackingEntry,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let mutations = crate::game::ninjutsu::enter_attacking(
        transaction.state(),
        context.pack,
        context.rules,
        target,
        entry,
    )?;
    if mutations.is_empty() {
        Ok(Vec::new())
    } else {
        stage_boundary_events(transaction, context, cause, parent, mutations)
    }
}
