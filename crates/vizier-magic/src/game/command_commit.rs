use super::{
    BoundaryPlan, BoundaryTransactionPlan, MagicCommandMeta, MagicEngine, MagicOutcome, PlayerId,
    RulesSource, faulted, initial_mutations, run_state_based_transaction,
};
use crate::game::{
    discard_replacement, draw_body_replacement, draw_selection_replacement, life_replacement,
    outside_game_replacement, skip_replacement,
};

#[inline]
fn plan_has_damage(plan: &BoundaryPlan) -> bool {
    [&plan.before, &plan.middle, &plan.post_middle, &plan.after]
        .into_iter()
        .flatten()
        .any(|event| matches!(event, crate::state::MagicEventKind::DamageDealt(_)))
}

#[inline]
fn plan_has_effect_discard(plan: &BoundaryPlan) -> bool {
    !plan.random_discards.is_empty()
        || plan
            .before_zone_change_batches
            .iter()
            .chain(&plan.middle_zone_change_batches)
            .chain(&plan.zone_change_batches)
            .flatten()
            .any(|request| {
                request.reason
                    == crate::state::ZoneMoveReason::Discard(crate::state::DiscardCause::Effect)
            })
}

pub(in crate::game) enum BoundaryPreparation {
    Ready(Box<BoundaryPlan>),
    Discard {
        player: PlayerId,
        source: vizier_core::ObjectId,
        cards: Vec<vizier_core::ObjectId>,
        random_witnesses: Vec<crate::game::in_flight::RandomDiscardWitness>,
    },
    DrawSelection {
        effect: crate::state::EffectId,
        player: PlayerId,
        spec: crate::game::in_flight::ObjectGroupChoiceSpec,
    },
    OutsideCard {
        effect: crate::state::EffectId,
        player: PlayerId,
        source: Option<vizier_core::ObjectId>,
        candidates: Vec<crate::state::CardComponentId>,
    },
    DrawReplacement {
        proposal: crate::game::in_flight::RuleReplacementProposal,
        options: Vec<crate::game::PendingReplacementOption>,
    },
}

impl MagicEngine {
    pub(in crate::game) fn commit_with_state_based_plan(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
        priority_holder: PlayerId,
    ) -> MagicOutcome {
        self.commit_replacement_plan(meta, source, plan, Some(priority_holder))
    }

    pub(in crate::game) fn commit_plan(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
    ) -> MagicOutcome {
        self.commit_replacement_plan(meta, source, plan, None)
    }

    fn commit_replacement_plan(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
        priority_holder: Option<PlayerId>,
    ) -> MagicOutcome {
        if let Some(holder) = priority_holder
            && let Some(outcome) =
                self.try_commit_settled_boundary_plan(meta, &source, &plan, holder)
        {
            return outcome;
        }
        self.commit_replacement_plan_slow(meta, source, plan, priority_holder)
    }

    pub(in crate::game) fn commit_replacement_plan_slow(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
        priority_holder: Option<PlayerId>,
    ) -> MagicOutcome {
        let plan = if !plan.mana_activations.is_empty()
            && self.pack.has_mana_damage()
            && crate::game::mana_damage::has_damage(self, &plan)
        {
            match crate::game::mana_damage::prepare(self, meta, &source, plan) {
                Ok(crate::game::mana_damage::Plan::Complete(plan)) => *plan,
                Ok(crate::game::mana_damage::Plan::Choice(choice, progress)) => {
                    return crate::game::mana_damage::suspend(self, meta, &choice, progress);
                }
                Err(error) => return faulted(error),
            }
        } else {
            plan
        };
        let plan = if self.state.has_face_down_rule(
            super::super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
        ) {
            super::super::face_down_cast::plan_reveals(self, plan)
        } else {
            plan
        };
        let (plan, life_order) = if self.needs_life_replacement(&plan) {
            match life_replacement::plan_command(self, &source, plan) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            }
        } else {
            (plan, None)
        };
        let (count_order, counted) = if self.pack.has_count_rules() {
            match crate::game::counted_replacement::plan_command(self, &source, &plan) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            }
        } else {
            (Vec::new(), None)
        };
        let life_order = life_order.or(counted);
        match self.prepare_after_life_replacements(plan, &mut 0) {
            Ok(BoundaryPreparation::Ready(plan)) => {
                // A life-order answer can resume this same uncommitted plan.
                // Another pending procedure retains its own answer history.
                if let Some(order) = life_order {
                    return life_replacement::suspend(self, meta, order.proposal, order.options);
                }
                self.count_order = count_order;
                let outcome = self.commit_prepared_plan(meta, source, *plan, priority_holder);
                self.count_order.clear();
                outcome
            }
            Ok(BoundaryPreparation::Discard {
                player,
                source,
                cards,
                random_witnesses,
            }) => discard_replacement::suspend_with_witnesses(
                self,
                meta,
                player,
                source,
                cards,
                random_witnesses,
            ),
            Ok(BoundaryPreparation::DrawSelection {
                effect,
                player,
                spec,
            }) => draw_selection_replacement::suspend(self, meta, effect, player, spec),
            Ok(BoundaryPreparation::OutsideCard {
                effect,
                player,
                source,
                candidates,
            }) => outside_game_replacement::suspend(self, meta, effect, player, source, candidates),
            Ok(BoundaryPreparation::DrawReplacement { proposal, options }) => {
                skip_replacement::suspend_draw_choice(self, meta, proposal, options)
            }
            Err(error) => faulted(error),
        }
    }

    /// Query replacements without opening a decision or committing any events.
    pub(in crate::game) fn prepare_boundary_plan(
        &self,
        plan: BoundaryPlan,
    ) -> Result<BoundaryPreparation, crate::game::EngineFault> {
        self.prepare_draws(plan, &mut 0)
    }

    /// `prepare_boundary_plan` for the draw of an instruction that goes one
    /// card at a time: `later` cards follow. A body that takes them leaves
    /// zero.
    pub(in crate::game) fn prepare_draws(
        &self,
        plan: BoundaryPlan,
        later: &mut i64,
    ) -> Result<BoundaryPreparation, crate::game::EngineFault> {
        let plan = if self.state.has_face_down_rule(
            super::super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
        ) {
            super::super::face_down_cast::plan_reveals(self, plan)
        } else {
            plan
        };
        let plan = if self.needs_life_replacement(&plan) {
            life_replacement::plan(self, plan)?
        } else {
            plan
        };
        self.prepare_after_life_replacements(plan, later)
    }

    #[inline]
    pub(super) fn needs_life_replacement(&self, plan: &BoundaryPlan) -> bool {
        self.in_flight.is_some()
            || !self.state.effects().is_empty()
            || self.pack.has_life_replacement()
            || (self.pack.has_lifelink() && plan_has_damage(plan))
    }

    fn prepare_after_life_replacements(
        &self,
        plan: BoundaryPlan,
        later: &mut i64,
    ) -> Result<BoundaryPreparation, super::EngineFault> {
        let plan = if self.in_flight.is_some()
            || ((self.pack.has_discard_replacement() || !self.state.effects().is_empty())
                && plan_has_effect_discard(&plan))
        {
            match discard_replacement::plan(self, plan)? {
                discard_replacement::DiscardReplacementPlan::Complete(plan) => *plan,
                discard_replacement::DiscardReplacementPlan::Choice {
                    player,
                    source,
                    cards,
                    random_witnesses,
                } => {
                    return Ok(BoundaryPreparation::Discard {
                        player,
                        source,
                        cards,
                        random_witnesses,
                    });
                }
            }
        } else {
            plan
        };
        let plan = if !self.state.effects().is_empty() && !plan.draws.is_empty() {
            match draw_selection_replacement::plan(self, plan)? {
                draw_selection_replacement::Plan::Complete(plan) => *plan,
                draw_selection_replacement::Plan::Choice {
                    effect,
                    player,
                    spec,
                } => {
                    return Ok(BoundaryPreparation::DrawSelection {
                        effect,
                        player,
                        spec,
                    });
                }
            }
        } else {
            plan
        };
        let plan = if !self.state.effects().is_empty() && !plan.draws.is_empty() {
            draw_body_replacement::plan(self, plan)?
        } else {
            plan
        };
        let plan = if !self.state.effects().is_empty() && !plan.draws.is_empty() {
            match outside_game_replacement::plan(self, plan)? {
                outside_game_replacement::Plan::Complete(plan) => *plan,
                outside_game_replacement::Plan::Choice {
                    effect,
                    player,
                    source,
                    candidates,
                } => {
                    return Ok(BoundaryPreparation::OutsideCard {
                        effect,
                        player,
                        source,
                        candidates,
                    });
                }
            }
        } else {
            plan
        };
        if plan.draws.is_empty() {
            return Ok(BoundaryPreparation::Ready(Box::new(plan)));
        }
        if self.in_flight.is_none()
            && self.state.effects().is_empty()
            && !self.pack.has_draw_replacement()
            && plan.draws.iter().all(|draw| draw.count > 0)
        {
            return Ok(BoundaryPreparation::Ready(Box::new(plan)));
        }
        Ok(
            match skip_replacement::plan_draw_replacements(self, plan, later)? {
                skip_replacement::DrawReplacementPlan::Complete(plan) => {
                    BoundaryPreparation::Ready(plan)
                }
                skip_replacement::DrawReplacementPlan::Choice { proposal, options } => {
                    BoundaryPreparation::DrawReplacement { proposal, options }
                }
            },
        )
    }

    /// Commit a plan whose replacements were queried against its staged prefix.
    pub(in crate::game) fn commit_prepared_plan(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        plan: BoundaryPlan,
        priority_holder: Option<PlayerId>,
    ) -> MagicOutcome {
        let mut initial = initial_mutations(plan);
        if matches!(
            source,
            RulesSource::Object(crate::state::ObjectReference::Live(_))
        ) {
            crate::game::spell_exit::keep_first_departure(&source, &mut initial);
        }
        crate::game::resolution_evaluation::commit_asking_entries(
            self,
            meta,
            source,
            initial,
            priority_holder,
        )
    }

    pub(in crate::game) fn commit_prepared_initial(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        initial: super::InitialPlan,
        priority_holder: Option<PlayerId>,
    ) -> MagicOutcome {
        self.commit_prepared_initial_with_prefixes(
            meta,
            source,
            Vec::new(),
            initial,
            priority_holder,
        )
    }

    pub(in crate::game) fn commit_prepared_initial_with_prefixes(
        &mut self,
        meta: MagicCommandMeta,
        source: RulesSource,
        initial_prefixes: Vec<Vec<crate::state::ResolutionMutation>>,
        mut initial: super::InitialPlan,
        priority_holder: Option<PlayerId>,
    ) -> MagicOutcome {
        let live_source = matches!(
            source,
            RulesSource::Object(crate::state::ObjectReference::Live(_))
        );
        if live_source {
            crate::game::spell_exit::keep_first_departure(&source, &mut initial);
            if self.pack.has_spell_exit_shuffle()
                && let Err(error) =
                    crate::game::spell_exit::add_shuffle(self.rules_query(), &source, &mut initial)
            {
                return faulted(error);
            }
            // Commander status belongs to card components, not object
            // designations, so an object-marker index cannot guard this plan.
            match crate::game::commander_redirect::plan(self, &source, &mut initial) {
                Ok(crate::game::commander_redirect::Redirect::Complete) => {}
                Ok(crate::game::commander_redirect::Redirect::Ask {
                    subject,
                    player,
                    spec,
                }) => {
                    return crate::game::commander_redirect::suspend(
                        self, meta, subject, player, spec,
                    );
                }
                Err(error) => return faulted(error),
            }
        }
        let suspended = if self.in_flight.is_some() {
            crate::game::mana_damage::clear_completed_cursor(self)
                .or_else(|| crate::game::commander_redirect::clear_completed_cursor(self))
                .or_else(|| crate::game::resolution_evaluation::clear_completed_cursor(self))
                .or_else(|| skip_replacement::clear_completed_draw_cursor(self))
                .or_else(|| life_replacement::clear_completed_cursor(self))
                .or_else(|| outside_game_replacement::clear_completed_cursor(self))
                .or_else(|| draw_selection_replacement::clear_completed_cursor(self))
                .or_else(|| discard_replacement::clear_completed_cursor(self))
                .or_else(|| crate::game::draw_choose_cards_pay_life::clear_completed_cursor(self))
                .or_else(|| crate::game::chosen_hand_discard::clear_completed_cursor(self))
                .or_else(|| crate::game::resource_equalization::clear_completed_cursor(self))
                .or_else(|| {
                    crate::game::each_player_discard_up_to_damage::clear_completed_cursor(self)
                })
                .or_else(|| crate::game::each_player_put_permanent::clear_completed_cursor(self))
        } else {
            None
        };
        self.invalidate_changed_commit_hash();
        let base_revision = self.state.revision;
        let progress = match run_state_based_transaction(
            &mut self.state,
            crate::game::query_environment::RulesEnvironment::new(
                &self.pack,
                &self.characteristic_rules,
                self.cost_query_regions.as_deref(),
            )
            .ordering(&self.count_order),
            BoundaryTransactionPlan {
                meta,
                source,
                initial_prefixes,
                initial,
                priority_holder,
                work_budget: self.work_budget,
                execution_mode: self.execution_mode,
            },
        ) {
            Ok(progress) => progress,
            Err(error) => {
                self.in_flight = suspended;
                return faulted(error);
            }
        };
        self.finish_boundary_progress(meta, base_revision, progress)
    }
}
