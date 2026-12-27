use super::{
    BoundaryPlan, BoundaryTransactionPlan, MagicCommandMeta, MagicEngine, MagicOutcome, PlayerId,
    RulesSource, faulted, initial_mutations, run_state_based_transaction,
};
use crate::game::{
    discard_replacement, draw_body_replacement, draw_selection_replacement, life_replacement,
    outside_game_replacement, skip_replacement,
};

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
        let plan = if crate::game::mana_damage::has_damage(self, &plan) {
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
        let plan = super::super::face_down_cast::plan_reveals(self, plan);
        let (plan, life_order) = match life_replacement::plan_command(self, &source, plan) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let (count_order, counted) =
            match crate::game::counted_replacement::plan_command(self, &source, &plan) {
                Ok(value) => value,
                Err(error) => return faulted(error),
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
        let plan = super::super::face_down_cast::plan_reveals(self, plan);
        self.prepare_after_life_replacements(life_replacement::plan(self, plan)?, later)
    }

    fn prepare_after_life_replacements(
        &self,
        plan: BoundaryPlan,
        later: &mut i64,
    ) -> Result<BoundaryPreparation, super::EngineFault> {
        let plan = match discard_replacement::plan(self, plan)? {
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
        crate::game::spell_exit::keep_first_departure(&source, &mut initial);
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
        crate::game::spell_exit::keep_first_departure(&source, &mut initial);
        if let Err(error) =
            crate::game::spell_exit::add_shuffle(self.rules_query(), &source, &mut initial)
        {
            return faulted(error);
        }
        match crate::game::commander_redirect::plan(self, &source, &mut initial) {
            Ok(crate::game::commander_redirect::Redirect::Complete) => {}
            Ok(crate::game::commander_redirect::Redirect::Ask {
                subject,
                player,
                spec,
            }) => {
                return crate::game::commander_redirect::suspend(self, meta, subject, player, spec);
            }
            Err(error) => return faulted(error),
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
