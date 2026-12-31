//! Complete decisions as search edges. An announcement is one edge: the
//! cast or activation with every prompt it asks answered and its payment
//! planned, ending at the committed position. Any other action the rules ask
//! for is an edge of its own. Cancelling an announcement is never an edge.

use std::collections::BTreeSet;

use super::simulation_actions::Context;
use super::{
    HypotheticalPosition, MAX_SIMULATION_ACTIONS, SimulationAction, SimulationActionKind,
    SimulationError, SimulationTransition,
};
use crate::AnalysisHandle;
use crate::game::in_flight::InFlightSubject;
use crate::state::ManaKind;

/// The protocol actions that carry out one decision, in order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimulationDecision {
    pub steps: Vec<SimulationAction>,
}

impl SimulationDecision {
    /// Whether the decision puts something new on the stack or the
    /// battlefield: a spell, an ability, a mana ability or a land. Anything
    /// else answers what the rules already ask.
    #[must_use]
    pub fn announces(&self) -> bool {
        self.steps.first().is_some_and(|step| announces(&step.kind))
    }
}

fn announces(kind: &SimulationActionKind) -> bool {
    matches!(
        kind,
        SimulationActionKind::Cast(_)
            | SimulationActionKind::PlayBackFace(_)
            | SimulationActionKind::ActivateAbility { .. }
            | SimulationActionKind::ActivateMana { .. }
            | SimulationActionKind::PlayLand(_)
    )
}

/// One decision and the position it reaches. An announcement is forked as
/// it is enumerated, since its completions are found by taking it; a
/// declaration or a pass answers what the rules ask in one step, so its
/// position is left until the search takes the edge, which on a wide board
/// is a small share of the thousands of declarations enumerated.
pub struct SimulationDecisionEdge {
    pub decision: SimulationDecision,
    pub position: Option<Box<HypotheticalPosition>>,
    pub work_used: u32,
}

impl SimulationDecisionEdge {
    /// The position this edge reaches from `root`, forked now if it was
    /// not at enumeration, with the work it took; `None` when that work
    /// exceeds `work_budget`.
    ///
    /// # Errors
    /// As [`HypotheticalPosition::fork_after`].
    pub fn reached(
        &self,
        root: &HypotheticalPosition,
        work_budget: u32,
    ) -> Result<Option<(HypotheticalPosition, u32)>, SimulationError> {
        match &self.position {
            Some(position) => Ok(Some(((**position).clone(), self.work_used))),
            None => root.advance_decision(&self.decision, work_budget),
        }
    }
}

/// Whether a decision of this kind is one step that answers what the rules
/// ask, never starting an announcement, so its position can wait.
fn answers_in_one_step(kind: &SimulationActionKind) -> bool {
    matches!(
        kind,
        SimulationActionKind::Attack { .. }
            | SimulationActionKind::Block(_)
            | SimulationActionKind::Damage(_)
            | SimulationActionKind::Pass
    )
}

impl SimulationDecision {
    /// Whether this decision is one step that answers what the rules ask,
    /// a declaration or a pass: enumerated without a position, and forked
    /// only when a search takes it.
    #[must_use]
    pub fn waits_for_the_search(&self) -> bool {
        matches!(self.steps.as_slice(), [step] if answers_in_one_step(&step.kind))
    }
}

pub struct SimulationDecisions {
    pub edges: Vec<SimulationDecisionEdge>,
    /// Full rules-choice coverage of every enumerated prompt.
    pub complete: bool,
    /// Every decision in the domain was enumerated before a bound.
    pub exhaustive: bool,
}

/// Most steps one decision may take; a longer announcement is a bounded
/// prefix and marks the enumeration incomplete.
pub const MAX_DECISION_STEPS: usize = 32;

struct Enumeration {
    limit: usize,
    work_budget: u32,
    complete: bool,
    exhaustive: bool,
    /// Whether a decision ends as its payment commits: the payments that
    /// answer a payment prompt outside an announcement, such as a resolving
    /// ability's optional cost.
    payment_only: bool,
}

impl HypotheticalPosition {
    /// Whether the actor is in the middle of announcing a spell or ability,
    /// answering its prompts or paying for it, or of paying for an attack
    /// or block declaration.
    #[must_use]
    pub fn announcement_pending(&self) -> bool {
        self.engine.in_flight.as_ref().is_some_and(|cursor| {
            matches!(
                cursor.subject,
                InFlightSubject::Cast(_)
                    | InFlightSubject::CastBack(_)
                    | InFlightSubject::ActivatedAbility(_)
                    | InFlightSubject::CombatDeclaration
            )
        })
    }

    /// The declines a payment prompt offers, one edge each, left unforked:
    /// the answer when no payment completes.
    fn declines(&self) -> Result<Vec<SimulationDecisionEdge>, SimulationError> {
        Ok(self
            .legal_actions(MAX_SIMULATION_ACTIONS)?
            .actions
            .into_iter()
            .filter(is_cancel)
            .map(|action| SimulationDecisionEdge {
                decision: SimulationDecision {
                    steps: vec![action],
                },
                position: None,
                work_used: 0,
            })
            .collect())
    }

    /// Whether a payment prompt is open for the actor.
    fn payment_prompt_open(&self) -> bool {
        self.engine.in_flight.as_ref().is_some_and(|cursor| {
            matches!(
                cursor.stage,
                crate::game::in_flight::InFlightStage::Payment(_)
            )
        })
    }

    /// The whole payments that answer the payment prompt open here, one
    /// [`SimulationActionKind::Pay`] each, found by the walk a decision
    /// takes, with a decline only when nothing else is legal.
    ///
    /// # Errors
    /// Unsupported choices and rules faults fail explicitly.
    pub fn payment_completions(
        &self,
        limit: usize,
        work_budget: u32,
    ) -> Result<super::SimulationActions, SimulationError> {
        let mut edges = Vec::new();
        let mut enumeration = Enumeration {
            limit,
            work_budget,
            complete: true,
            exhaustive: true,
            payment_only: true,
        };
        enumeration.finish(self.clone(), Vec::new(), 0, None, &[], &mut edges)?;
        if edges.is_empty() {
            edges.extend(self.declines()?);
        }
        let mut actions = edges
            .into_iter()
            .filter_map(|edge| match edge.decision.steps.as_slice() {
                [step] => Some(step.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        actions.sort();
        actions.dedup();
        Ok(super::SimulationActions {
            actions,
            complete: enumeration.complete,
            enumeration_complete: enumeration.exhaustive,
        })
    }

    /// Whether some attack or block the actor may declare costs mana: then
    /// a declaration is announced and paid for, not answered in one step.
    fn declarations_may_cost(&self) -> bool {
        let observer_free = self.engine.rules_query().has_static_free_battlefield();
        if observer_free && !crate::state::verifying_memos() {
            return false;
        }
        let engine = &self.engine;
        let actor = self.actor();
        let battlefield =
            engine.objects_in(engine.location(crate::state::ZoneKind::Battlefield, None));
        let own = battlefield
            .iter()
            .copied()
            .filter(|object| engine.controller(*object) == Some(actor))
            .collect::<Vec<_>>();
        let attacks = engine
            .active_flow()
            .combat
            .as_deref()
            .map(crate::game::combat_blocker_count::AttackIndex::new);
        let may_cost = own.iter().any(|object| {
            super::super::combat_attack_payment::attack_may_cost_mana(engine, actor, *object)
                || attacks.as_ref().is_some_and(|index| {
                    index
                        .groups()
                        .any(|members| engine.paid_block_cost(*object, members).generic > 0)
                })
        });
        if observer_free && crate::state::verifying_memos() {
            assert!(
                !may_cost,
                "observer-free battlefield should never have paid combat declarations"
            );
        }
        may_cost
    }

    /// Whether declaring as `action` does costs mana.
    fn declaration_costs(
        &self,
        context: &Context,
        action: &SimulationAction,
    ) -> Result<bool, SimulationError> {
        Ok(
            match super::simulation_actions::context_command(context, action)? {
                crate::MagicCommand::DeclareAttackers {
                    attackers,
                    defender,
                    attacker_defenders,
                    ..
                } => super::super::combat_attack_payment::generic_cost(
                    &self.engine,
                    self.actor(),
                    &attackers,
                    &super::super::combat_attack_payment::targets(
                        &attackers,
                        defender,
                        &attacker_defenders,
                    ),
                )
                .is_some_and(|cost| cost > 0),
                crate::MagicCommand::DeclareBlockers { blocks } => {
                    self.engine.block_cost(&blocks).generic > 0
                }
                _ => false,
            },
        )
    }

    /// The position `decision` reaches, taking its steps in order, with the
    /// work that took; `None` when the steps do not fit `work_budget`.
    ///
    /// # Errors
    /// As [`Self::fork_after`].
    ///
    /// # Panics
    /// Memo verification asserts that fused and stepwise decisions agree.
    pub fn advance_decision(
        &self,
        decision: &SimulationDecision,
        work_budget: u32,
    ) -> Result<Option<(Self, u32)>, SimulationError> {
        if decision.steps.len() >= 2
            && let std::ops::ControlFlow::Break(fused) =
                self.try_advance_fused_simple_decision(decision, work_budget)?
        {
            if crate::state::verifying_memos() {
                let expected = self.advance_decision_steps(decision, work_budget)?;
                match (&fused, &expected) {
                    (Some((f_pos, f_used)), Some((e_pos, e_used))) => {
                        assert_eq!(
                            f_used, e_used,
                            "fused simple decision work_used disagreed with multi-step path"
                        );
                        assert_eq!(
                            f_pos.engine.state.canonical_hash(),
                            e_pos.engine.state.canonical_hash(),
                            "fused simple decision state disagreed with multi-step path"
                        );
                    }
                    (None, None) => {}
                    _ => panic!(
                        "fused simple decision legality disagreed with multi-step path: fused={} expected={}",
                        fused.is_some(),
                        expected.is_some()
                    ),
                }
            }
            return Ok(fused);
        }
        self.advance_decision_steps(decision, work_budget)
    }

    fn try_advance_fused_simple_decision(
        &self,
        decision: &SimulationDecision,
        work_budget: u32,
    ) -> Result<super::hypothetical::FusedDecision, SimulationError> {
        let steps_len = u32::try_from(decision.steps.len()).unwrap_or(u32::MAX);
        if !(2..=3).contains(&steps_len)
            || work_budget < steps_len
            || self.engine.execution_mode != crate::ExecutionMode::Search
            || self.engine.in_flight.is_some()
            || self.engine.boundary_work.is_some()
            || self.semantic_pending.is_some()
        {
            return Ok(std::ops::ControlFlow::Continue(()));
        }
        let actor = self.actor();
        if !decision.steps.iter().all(|step| step.player == actor) {
            return Ok(std::ops::ControlFlow::Continue(()));
        }
        let mut cached_ctx: Option<std::sync::Arc<Context>> = None;
        let mut resolve_obj = |handle: AnalysisHandle| -> Option<vizier_core::ObjectId> {
            if let Some(direct) = super::direct_search::decode_direct_handle(handle) {
                return Some(direct);
            }
            if cached_ctx.is_none() {
                cached_ctx = Context::new(self, actor).ok();
            }
            cached_ctx.as_deref()?.object(handle).ok()
        };
        let resolve_target =
            |target: &super::SimulationTarget,
             resolve_obj: &mut dyn FnMut(AnalysisHandle) -> Option<vizier_core::ObjectId>|
             -> Option<crate::state::TargetRef> {
                match target {
                    super::SimulationTarget::Player(p) => Some(crate::state::TargetRef::Player(*p)),
                    super::SimulationTarget::Card(h) => {
                        resolve_obj(*h).map(crate::state::TargetRef::Object)
                    }
                }
            };
        let resolve_simple_pay =
            |sel: &super::SimulationPaymentSelection,
             resolve_obj: &mut dyn FnMut(AnalysisHandle) -> Option<vizier_core::ObjectId>|
             -> Option<Vec<crate::ManaAbilityActivation>> {
                if sel.assist_player.is_some()
                    || sel.assist_amount.is_some()
                    || sel.phyrexian_life != 0
                    || !sel.triggered_mana.is_empty()
                    || !sel.special_sources.is_empty()
                    || !sel.floating.is_empty()
                    || !sel.floating_assignments.is_empty()
                    || !sel.sacrifices.is_empty()
                    || !sel.counters.is_empty()
                {
                    return None;
                }
                let mut sources = Vec::with_capacity(sel.sources.len());
                for src in &sel.sources {
                    if src.counters_removed.is_some() || src.sacrifice.is_some() {
                        return None;
                    }
                    sources.push(crate::ManaAbilityActivation {
                        source: resolve_obj(src.source)?,
                        ability_ordinal: src.ordinal,
                        mana_kind: src.mana,
                        sacrifice: None,
                        counters_removed: None,
                    });
                }
                Some(sources)
            };
        match decision.steps.as_slice() {
            [first, second] => match (&first.kind, &second.kind) {
                (SimulationActionKind::Cast(card), SimulationActionKind::Pay(sel)) => {
                    let Some(object) = resolve_obj(*card) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(sources) = resolve_simple_pay(sel, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    self.advance_fused_simple_decision(actor, work_budget, 2, |engine, meta| {
                        engine.try_submit_search_simple_cast(meta, object, None, &sources)
                    })
                }
                (
                    SimulationActionKind::ActivateAbility { source, ordinal },
                    SimulationActionKind::ChooseTarget(target),
                ) => {
                    let Some(object) = resolve_obj(*source) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(target_ref) = resolve_target(target, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let activation = crate::AbilityActivation {
                        source: object,
                        ability_ordinal: *ordinal,
                    };
                    self.advance_fused_simple_decision(actor, work_budget, 2, |engine, meta| {
                        engine.try_submit_search_simple_activation(
                            meta,
                            activation,
                            Some(target_ref),
                            &[],
                        )
                    })
                }
                (
                    SimulationActionKind::ActivateAbility { source, ordinal },
                    SimulationActionKind::Pay(sel),
                ) => {
                    let Some(object) = resolve_obj(*source) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(sources) = resolve_simple_pay(sel, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let activation = crate::AbilityActivation {
                        source: object,
                        ability_ordinal: *ordinal,
                    };
                    self.advance_fused_simple_decision(actor, work_budget, 2, |engine, meta| {
                        engine.try_submit_search_simple_activation(meta, activation, None, &sources)
                    })
                }
                _ => Ok(std::ops::ControlFlow::Continue(())),
            },
            [first, second, third] => match (&first.kind, &second.kind, &third.kind) {
                (
                    SimulationActionKind::Cast(card),
                    SimulationActionKind::ChooseTarget(target),
                    SimulationActionKind::Pay(sel),
                ) => {
                    let Some(object) = resolve_obj(*card) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(target_ref) = resolve_target(target, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(sources) = resolve_simple_pay(sel, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    self.advance_fused_simple_decision(actor, work_budget, 3, |engine, meta| {
                        engine.try_submit_search_simple_cast(
                            meta,
                            object,
                            Some(target_ref),
                            &sources,
                        )
                    })
                }
                (
                    SimulationActionKind::ActivateAbility { source, ordinal },
                    SimulationActionKind::ChooseTarget(target),
                    SimulationActionKind::Pay(sel),
                ) => {
                    let Some(object) = resolve_obj(*source) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(target_ref) = resolve_target(target, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let Some(sources) = resolve_simple_pay(sel, &mut resolve_obj) else {
                        return Ok(std::ops::ControlFlow::Continue(()));
                    };
                    let activation = crate::AbilityActivation {
                        source: object,
                        ability_ordinal: *ordinal,
                    };
                    self.advance_fused_simple_decision(actor, work_budget, 3, |engine, meta| {
                        engine.try_submit_search_simple_activation(
                            meta,
                            activation,
                            Some(target_ref),
                            &sources,
                        )
                    })
                }
                _ => Ok(std::ops::ControlFlow::Continue(())),
            },
            _ => Ok(std::ops::ControlFlow::Continue(())),
        }
    }

    fn advance_decision_steps(
        &self,
        decision: &SimulationDecision,
        work_budget: u32,
    ) -> Result<Option<(Self, u32)>, SimulationError> {
        let root_ctx = if decision.steps.len() > 1 && !self.direct_handles {
            Context::new(self, self.actor()).ok()
        } else {
            None
        };
        let root_revision = self.engine.state.revision;
        let mut position = self.clone();
        let mut used = 0_u32;
        for (step_idx, step) in decision.steps.iter().enumerate() {
            let remaining = work_budget.saturating_sub(used);
            if remaining == 0 {
                return Ok(None);
            }
            let transition = if step_idx > 0
                && position.engine.state.revision == root_revision
                && position.semantic_pending.is_none()
                && !super::hypothetical::is_payment_part(step)
                && let Some(ctx) = root_ctx.as_deref()
                && let Some(fast) =
                    super::simulation_actions::fast_in_flight_command(&position, ctx, step)
            {
                let command = fast?;
                if crate::state::verifying_memos() {
                    let expected = super::simulation_actions::command(&position, step)?;
                    assert_eq!(
                        command, expected,
                        "fast in-flight command disagreed with projected command"
                    );
                }
                position.advance_command(step.player, command, remaining)?
            } else {
                position.advance_owned(step, remaining)?
            };
            match transition {
                SimulationTransition::Complete {
                    position: next,
                    work_used,
                    ..
                } => {
                    position = next;
                    used = used.saturating_add(work_used);
                }
                // A step production refuses ends this decision's line; the
                // caller drops the edge rather than offering it.
                SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
                    return Ok(None);
                }
            }
        }
        Ok(Some((position, used)))
    }

    /// Enumerates the actor's complete decisions and the positions they
    /// reach, at most `limit` of them, spending at most `work_budget` rules
    /// work on each step. A position inside an announcement, such as a root
    /// reached by replaying the announcement so far, enumerates the ways to
    /// finish it.
    ///
    /// Payments choose among certified source classes rather than identical
    /// objects, in nondecreasing handle order, so one multiset of sources is
    /// one plan. Sources stop being added once nothing remains to pay.
    ///
    /// A standalone activation of a certified fixed basic source is left out
    /// unless something on the stack targets that source. Floating its mana
    /// and spending it later in the same window is the plan that pays with it
    /// directly, and floating it unspent only costs life at the end of the
    /// phase; so the edge is dominated, not merely unlikely. A source about
    /// to be removed keeps its activation, and so does every source with
    /// another output, cost or ability, and every creature, which loops
    /// such as Basalt Monolith's need.
    ///
    /// # Errors
    /// Unsupported mandatory choices and rules faults fail explicitly.
    pub fn decisions(
        &self,
        limit: usize,
        work_budget: u32,
    ) -> Result<SimulationDecisions, SimulationError> {
        let _span = crate::state::profile::span("decisions");
        self.enumerate_decisions(limit, work_budget, false, false)
    }

    /// As [`Self::decisions`], except simple land drops and ordinary hand
    /// spell casts (zero or one simple target group, pure zero-cost tap mana
    /// sources, empty floating pool) are enumerated analytically with
    /// `position: None` so search trees only fork and execute edges they
    /// actually expand.
    ///
    /// # Errors
    /// As [`Self::decisions`].
    pub fn decisions_for_search(
        &self,
        limit: usize,
        work_budget: u32,
    ) -> Result<SimulationDecisions, SimulationError> {
        let _span = crate::state::profile::span("decisions_for_search");
        self.enumerate_decisions(limit, work_budget, false, true)
    }

    /// As [`Self::decisions_for_search`], additionally allowing internal search
    /// nodes with `direct_handles` to enumerate directly over `ObjectId`s
    /// without building a `ViewerProjection` or `MagicView`.
    pub(crate) fn decisions_for_search_direct(
        &self,
        limit: usize,
        work_budget: u32,
        skip_mana: bool,
    ) -> Result<SimulationDecisions, SimulationError> {
        let _span = crate::state::profile::span("decisions_for_search");
        if let Some(direct) =
            super::direct_search::try_enumerate_decisions_direct(self, limit, skip_mana)
        {
            if crate::state::verifying_memos() {
                super::direct_search::verify_direct_decisions_against_reference(
                    self,
                    &direct,
                    limit,
                    work_budget,
                    skip_mana,
                )?;
            }
            return Ok(direct);
        }
        self.enumerate_decisions(limit, work_budget, false, true)
    }

    pub(super) fn decisions_for_search_via_projection(
        &self,
        limit: usize,
        work_budget: u32,
    ) -> Result<SimulationDecisions, SimulationError> {
        self.enumerate_decisions(limit, work_budget, false, true)
    }

    /// The decisions that announce nothing, as [`Self::decisions`] finds
    /// them: past its horizon a search plays out only what is already
    /// under way, and announcing every spell and ability to leave each
    /// out cost it most of its enumeration. Empty when every decision
    /// announces, with no decline offered in their place.
    ///
    /// # Errors
    /// As [`Self::decisions`].
    pub fn quiet_decisions(
        &self,
        limit: usize,
        work_budget: u32,
    ) -> Result<SimulationDecisions, SimulationError> {
        let _span = crate::state::profile::span("quiet_decisions");
        self.enumerate_decisions(limit, work_budget, true, false)
    }

    /// As [`Self::quiet_decisions`], using direct `ObjectId`-native enumeration
    /// on internal search nodes without building a `ViewerProjection`.
    pub(crate) fn quiet_decisions_direct(
        &self,
        limit: usize,
        work_budget: u32,
    ) -> Result<SimulationDecisions, SimulationError> {
        let _span = crate::state::profile::span("quiet_decisions");
        if let Some(direct) =
            super::direct_search::try_enumerate_quiet_decisions_direct(self, limit)
        {
            if crate::state::verifying_memos() {
                let reference = self.enumerate_decisions(limit, work_budget, true, false)?;
                assert_eq!(
                    direct.edges.len(),
                    reference.edges.len(),
                    "direct quiet enumeration edge count disagreed with ViewerProjection (direct={}, ref={})",
                    direct.edges.len(),
                    reference.edges.len()
                );
                assert_eq!(
                    (direct.complete, direct.exhaustive),
                    (reference.complete, reference.exhaustive),
                    "direct quiet enumeration flags disagreed with ViewerProjection"
                );
            }
            return Ok(direct);
        }
        self.enumerate_decisions(limit, work_budget, true, false)
    }

    fn enumerate_decisions(
        &self,
        limit: usize,
        work_budget: u32,
        quiet: bool,
        defer_announcements: bool,
    ) -> Result<SimulationDecisions, SimulationError> {
        let mut edges = Vec::new();
        let mut enumeration = Enumeration {
            limit,
            work_budget,
            complete: true,
            exhaustive: true,
            payment_only: false,
        };
        if self.announcement_pending() {
            enumeration.finish(self.clone(), Vec::new(), 0, None, &[], &mut edges)?;
        } else if self.payment_prompt_open() {
            enumeration.payment_only = true;
            enumeration.finish(self.clone(), Vec::new(), 0, None, &[], &mut edges)?;
            // A payment nothing here completes -- floating mana short of a
            // resolving spell's cost -- is declined.
            if edges.is_empty() {
                edges.extend(self.declines()?);
            }
        } else {
            // As many actions as decisions are wanted: a declaration is one
            // decision each, and on a wide board there are thousands more
            // than any search reads. A bound that cuts them marks the
            // enumeration as it would have.
            let actions = self.legal_actions(limit.min(MAX_SIMULATION_ACTIONS))?;
            enumeration.complete &= actions.complete;
            enumeration.exhaustive &= actions.enumeration_complete;
            let context = Context::new(self, self.actor())?;
            // The battlefield by handle, once for every mana activation
            // the fixed-source rule reads.
            let battlefield = actions
                .actions
                .iter()
                .any(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
                .then(|| context.battlefield_by_handle())
                .transpose()?;
            // Two cards of one definition and owner in the actor's own hand
            // are the same card to play: whichever goes, the other stays.
            // Keeping both doubled every land drop and every cast of a
            // duplicate, and a Shandalar deck holds four of most things.
            let hand = context.own_hand_by_handle()?;
            let has_combat_declaration = actions.actions.iter().any(|action| {
                matches!(
                    action.kind,
                    SimulationActionKind::Attack { .. } | SimulationActionKind::Block(_)
                )
            });
            let declarations_cost = has_combat_declaration && self.declarations_may_cost();
            let mut played = BTreeSet::new();
            let mut declines = Vec::new();
            let mut announced = false;
            let mut lazy_classes: Option<
                std::collections::BTreeMap<AnalysisHandle, vizier_core::Hash256>,
            > = None;
            for action in actions.actions {
                if quiet && announces(&action.kind) {
                    announced = true;
                    continue;
                }
                if let SimulationActionKind::PlayLand(source) | SimulationActionKind::Cast(source) =
                    action.kind
                    && let Some(card) = hand.get(&source)
                    && !played.insert((
                        matches!(action.kind, SimulationActionKind::PlayLand(_)),
                        *card,
                    ))
                {
                    continue;
                }
                if is_cancel(&action) {
                    // Not an edge while anything else is legal; see the
                    // fallback below.
                    declines.push(action);
                    continue;
                }
                if let SimulationActionKind::ActivateMana {
                    source,
                    ordinal,
                    mana,
                    accepted: None,
                } = action.kind
                    && let Some(battlefield) = &battlefield
                    && !targeted_on_stack(&context, source)
                    && self.fixed_basic_source(&context, battlefield, source, ordinal, mana)?
                {
                    continue;
                }
                if edges.len() >= limit {
                    enumeration.exhaustive = false;
                    break;
                }
                // A declaration that costs mana is paid for as it is made,
                // so it is announced like a spell: one edge a payment.
                if answers_in_one_step(&action.kind)
                    && !(declarations_cost && self.declaration_costs(&context, &action)?)
                {
                    edges.push(SimulationDecisionEdge {
                        decision: SimulationDecision {
                            steps: vec![action],
                        },
                        position: None,
                        work_used: 0,
                    });
                    continue;
                }
                if defer_announcements && enumeration.work_budget >= 1 {
                    if let SimulationActionKind::PlayLand(source) = action.kind
                        && let Ok(object) = context.object(source)
                        && self
                            .engine
                            .can_defer_simple_play_land(action.player, object)
                    {
                        if crate::state::verifying_memos() {
                            let mut ref_enum = Enumeration {
                                limit: limit.saturating_sub(edges.len()),
                                work_budget: enumeration.work_budget,
                                complete: enumeration.complete,
                                exhaustive: enumeration.exhaustive,
                                payment_only: false,
                            };
                            let mut ref_edges = Vec::new();
                            if let Some((child, work)) = ref_enum.step(self, &action)? {
                                ref_enum.finish(
                                    child,
                                    vec![action.clone()],
                                    work,
                                    None,
                                    &[],
                                    &mut ref_edges,
                                )?;
                            }
                            assert_eq!(
                                ref_edges.len(),
                                1,
                                "deferred PlayLand expected 1 eager edge"
                            );
                            assert_eq!(
                                ref_edges[0].decision.steps,
                                vec![action.clone()],
                                "deferred PlayLand steps disagreed with eager"
                            );
                        }
                        edges.push(SimulationDecisionEdge {
                            decision: SimulationDecision {
                                steps: vec![action],
                            },
                            position: None,
                            work_used: 0,
                        });
                        continue;
                    }
                    if let SimulationActionKind::Cast(source) = action.kind
                        && enumeration.try_defer_simple_cast(
                            self,
                            &context,
                            source,
                            &action,
                            &mut lazy_classes,
                            &mut edges,
                        )?
                    {
                        continue;
                    }
                    if let SimulationActionKind::ActivateAbility { source, ordinal } = action.kind
                        && enumeration.try_defer_simple_activation(
                            self,
                            &context,
                            source,
                            ordinal,
                            &action,
                            &mut lazy_classes,
                            &mut edges,
                        )?
                    {
                        continue;
                    }
                }
                let Some((child, work)) = enumeration.step(self, &action)? else {
                    continue;
                };
                enumeration.finish(child, vec![action], work, None, &[], &mut edges)?;
            }
            // A cancel at a root the enumeration did not announce into is an
            // answer the rules asked for, not an abandonment. The case that
            // matters is a resolving ability's optional payment the actor
            // cannot afford, a "you may pay" trigger with every source
            // tapped: declining is the only way the game goes on, and
            // dropping it left the actor with no legal decision and stopped
            // the search. Offered only when nothing else is, so a cancel
            // never competes with a real decision.
            if edges.is_empty() && !announced {
                for action in declines {
                    edges.push(SimulationDecisionEdge {
                        decision: SimulationDecision {
                            steps: vec![action],
                        },
                        position: None,
                        work_used: 0,
                    });
                }
            }
        }
        Ok(SimulationDecisions {
            edges,
            complete: enumeration.complete,
            exhaustive: enumeration.exhaustive,
        })
    }
}

impl Enumeration {
    /// Forks one step; a step that does not fit the budget is left out and
    /// marks the enumeration incomplete.
    fn step(
        &mut self,
        position: &HypotheticalPosition,
        action: &SimulationAction,
    ) -> Result<Option<(HypotheticalPosition, u32)>, SimulationError> {
        let _span = crate::state::profile::span("enumeration_step");
        match position.fork_after(action, self.work_budget)? {
            SimulationTransition::Complete {
                position,
                work_used,
                ..
            } => Ok(Some((position, work_used))),
            SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
                self.exhaustive = false;
                Ok(None)
            }
        }
    }

    /// Advances an owned position by one step without an extra fork.
    fn step_owned(
        &mut self,
        position: HypotheticalPosition,
        action: &SimulationAction,
    ) -> Result<Option<(HypotheticalPosition, u32)>, SimulationError> {
        let _span = crate::state::profile::span("enumeration_step");
        match position.advance_owned(action, self.work_budget)? {
            SimulationTransition::Complete {
                position,
                work_used,
                ..
            } => Ok(Some((position, work_used))),
            SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
                self.exhaustive = false;
                Ok(None)
            }
        }
    }

    /// Finishes the announcement `position` is inside, collecting one edge
    /// per way to complete it.
    ///
    /// A payment is walked by staging its parts on copies of the position,
    /// with no command: `prompt` is the position the payment was asked at
    /// and how many steps reached it, and `parts` what was staged since, by
    /// object, as a handle names an object in one position only. Each
    /// complete payment is then one [`SimulationActionKind::Pay`] from that
    /// position, through production.
    fn finish(
        &mut self,
        position: HypotheticalPosition,
        steps: Vec<SimulationAction>,
        work: u32,
        prompt: Option<(&HypotheticalPosition, usize)>,
        parts: &[crate::game::PaymentPart],
        edges: &mut Vec<SimulationDecisionEdge>,
    ) -> Result<(), SimulationError> {
        // A payment walked on its own ends only as it commits.
        if !self.payment_only && !position.announcement_pending() {
            edges.push(SimulationDecisionEdge {
                decision: SimulationDecision { steps },
                position: Some(Box::new(position)),
                work_used: work,
            });
            return Ok(());
        }
        let _span = crate::state::profile::span("enumeration_announcement");
        if steps.len() >= MAX_DECISION_STEPS {
            self.exhaustive = false;
            return Ok(());
        }
        let actions = position.legal_actions(MAX_SIMULATION_ACTIONS)?;
        self.complete &= actions.complete;
        self.exhaustive &= actions.enumeration_complete;
        if prompt.is_none()
            && position.payment_prompt_open()
            && self.work_budget >= 1
            && self.try_fast_simple_mana_payment(
                &position,
                &actions.actions,
                &steps,
                work,
                edges,
            )?
        {
            return Ok(());
        }
        let paying = actions.actions.iter().any(|action| {
            matches!(
                action.kind,
                SimulationActionKind::PaySource { .. }
                    | SimulationActionKind::PaySpecial(_)
                    | SimulationActionKind::SpendFloating(_)
            )
        });
        let mut choices = if paying {
            payment_choices(&position, &actions.actions, &steps)?
        } else {
            actions
                .actions
                .iter()
                .filter(|action| !is_cancel(action))
                .cloned()
                .collect()
        };
        // A cancel abandons an announcement the enumeration itself began,
        // which returns to a position the search already has, so it is not an
        // edge. `steps` is what the enumeration took to get here, so an empty
        // one means the announcement was already open when the search
        // arrived: the rules asked, and the search did not. With nothing else
        // legal the cancel is then the remaining answer, not an abandonment.
        // An optional payment the actor cannot afford is the case that
        // matters, a "you may pay" trigger with every source tapped, and
        // dropping its decline left the actor with no legal decision at all.
        //
        // The condition is both halves. Offering a cancel deeper in the walk
        // produces a decision that announces a spell and then takes it back,
        // which is a legal no-op the search will repeat forever.
        if choices.is_empty() && steps.is_empty() {
            choices = actions
                .actions
                .iter()
                .filter(|action| is_cancel(action))
                .cloned()
                .collect();
        }
        let mut choices_iter = choices.into_iter().peekable();
        while let Some(choice) = choices_iter.next() {
            if edges.len() >= self.limit {
                self.exhaustive = false;
                return Ok(());
            }
            if super::hypothetical::is_payment_part(&choice) {
                let Ok(part) = position.payment_part(&choice) else {
                    self.exhaustive = false;
                    continue;
                };
                let Some((child, used)) = self.step(&position, &choice)? else {
                    continue;
                };
                let mut next = steps.clone();
                next.push(choice);
                let mut staged = parts.to_vec();
                staged.push(part);
                let asked = prompt.unwrap_or((&position, steps.len()));
                self.finish(
                    child,
                    next,
                    work.saturating_add(used),
                    Some(asked),
                    &staged,
                    edges,
                )?;
                continue;
            }
            let is_last = choices_iter.peek().is_none();
            let (next, stepped) = match (prompt, &choice.kind) {
                (Some((asked, reached)), SimulationActionKind::CommitPayment) => {
                    let Ok(pay) = asked.payment_action(choice.player, parts) else {
                        self.exhaustive = false;
                        continue;
                    };
                    let stepped = self.step(asked, &pay)?;
                    let mut next = steps[..reached].to_vec();
                    next.push(pay);
                    (next, stepped)
                }
                _ if is_last => {
                    let mut next = steps;
                    let stepped = self.step_owned(position, &choice)?;
                    next.push(choice);
                    if let Some((child, used)) = stepped {
                        if self.payment_only {
                            edges.push(SimulationDecisionEdge {
                                decision: SimulationDecision { steps: next },
                                position: Some(Box::new(child)),
                                work_used: work.saturating_add(used),
                            });
                        } else {
                            self.finish(child, next, work.saturating_add(used), None, &[], edges)?;
                        }
                    }
                    return Ok(());
                }
                _ => {
                    let stepped = self.step(&position, &choice)?;
                    let mut next = steps.clone();
                    next.push(choice);
                    (next, stepped)
                }
            };
            let Some((child, used)) = stepped else {
                continue;
            };
            if self.payment_only {
                edges.push(SimulationDecisionEdge {
                    decision: SimulationDecision { steps: next },
                    position: Some(Box::new(child)),
                    work_used: work.saturating_add(used),
                });
                continue;
            }
            self.finish(child, next, work.saturating_add(used), None, &[], edges)?;
        }
        Ok(())
    }

    /// Walks a pure simple-source mana payment (zero-cost tap permanents with
    /// fixed single-unit output, empty floating pool, and no sacrifices,
    /// counters, special sources, triggered mana, or optional modes) directly
    /// in memory without cloning `MagicEngine` or projecting `MagicView` at
    /// every intermediate staged source. Returns `Ok(true)` when handled.
    fn try_fast_simple_mana_payment(
        &mut self,
        position: &HypotheticalPosition,
        actions: &[SimulationAction],
        steps: &[SimulationAction],
        work: u32,
        edges: &mut Vec<SimulationDecisionEdge>,
    ) -> Result<bool, SimulationError> {
        let player = position.actor();
        let context = Context::new(position, player)?;
        let Some(payment) = &context.view.payment else {
            return Ok(false);
        };
        if payment.remaining.is_empty()
            || !payment.assist_players.is_empty()
            || payment.assist_maximum.is_some()
            || payment.alternative_life_cost.is_some()
            || !context.phyrexian_payment.is_empty()
            || !payment.sacrifices.is_empty()
            || !payment.floating.is_empty()
            || payment.teamwork_available.is_available()
            || payment.bargain_available.is_available()
            || payment.kicker_available
            || payment.second_kicker_available
            || !payment.replicate_available.is_empty()
            || payment.buyback_available.is_available()
            || context.payment_costs_satisfied == Some(false)
            || payment.auto_pay_available
        {
            return Ok(false);
        }
        let engine = &position.engine;
        let Some(in_flight) = engine.in_flight.as_ref() else {
            return Ok(false);
        };
        if !in_flight.activated_mana_abilities.is_empty()
            || !in_flight.activated_special_mana.is_empty()
            || !in_flight.spent_floating.is_empty()
            || !in_flight.source_mana_rewards.is_empty()
            || !engine.player(player).is_some_and(|p| p.mana.is_empty())
            || crate::game::payment::delve::applies(engine, player, in_flight.subject)
            || crate::game::controlled_play::is_instructed_cast(engine, in_flight.subject)
        {
            return Ok(false);
        }
        if payment.sources.iter().any(|offer| {
            offer.special_source.is_some()
                || offer.sacrifice.is_some()
                || offer.counter_payment_limit.unwrap_or(0) != 0
                || !offer.triggered_mana_options.is_empty()
        }) {
            return Ok(false);
        }
        let mut source_actions = Vec::new();
        for action in actions {
            match action.kind {
                SimulationActionKind::PaySource {
                    sacrifice: None,
                    counters_removed: None,
                    accepted: None,
                    ..
                } => source_actions.push(action.clone()),
                SimulationActionKind::CancelPayment | SimulationActionKind::CommitPayment => {}
                _ => return Ok(false),
            }
        }
        if source_actions.is_empty() {
            return Ok(false);
        }
        let Some(cost_ctx) = engine.simple_payment_cost_context() else {
            return Ok(false);
        };
        let mut candidates = Vec::with_capacity(source_actions.len());
        let mut all_activations = Vec::with_capacity(source_actions.len());
        for action in &source_actions {
            let SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                ..
            } = action.kind
            else {
                return Ok(false);
            };
            let object = context.object(source)?;
            let activation = crate::ManaAbilityActivation {
                source: object,
                ability_ordinal: ordinal,
                mana_kind: mana,
                sacrifice: None,
                counters_removed: None,
            };
            if crate::game::payment::delve::is_delve(activation)
                || crate::game::payment::convoke::is_tapping(activation)
                || engine.is_zone_card(object)
                || engine.mana_activation_disposes_object(activation, object)
                || engine.mana_source_life_cost(activation) != 0
                || !engine
                    .mana_activation_requirements(activation)
                    .is_some_and(|reqs| reqs.is_empty())
                || !engine
                    .optional_triggered_mana_selections(activation)
                    .is_ok_and(|opts| opts.is_empty())
            {
                return Ok(false);
            }
            let Ok(crate::game::payment::ManaProductionQuery::Single(unit)) =
                engine.mana_production(activation)
            else {
                return Ok(false);
            };
            all_activations.push(activation);
            candidates.push(SimpleManaCandidate {
                handle: source,
                object,
                activation,
                unit,
                group: None,
            });
        }
        // Ensure no locked mana/sacrifice source can newly unlock after staging
        // one source, and no counted mana ability changes output as lands tap.
        let full_candidates = engine.payment_mana_candidates(player, in_flight.subject, true);
        if full_candidates.len() != all_activations.len()
            || !full_candidates
                .iter()
                .all(|cand| all_activations.contains(cand))
            || engine.has_counted_mana_sources(player, in_flight.subject, &all_activations)
        {
            return Ok(false);
        }
        let (group_ids, group_count) =
            position.basic_payment_source_group_ids(&context, &source_actions)?;
        if group_count > 64 {
            return Ok(false);
        }
        for (cand, group) in candidates.iter_mut().zip(group_ids) {
            cand.group = group;
        }
        let initial_remaining = cost_ctx.remaining(&[]);
        if initial_remaining.is_empty()
            || !candidates
                .iter()
                .any(|cand| pays_something_req(cand.unit.kind, &initial_remaining))
        {
            // Let the ordinary path handle root prompts with empty choices
            // (e.g. an unaffordable cancelable root payment).
            return Ok(false);
        }
        let mut plan = SimpleManaWalk {
            position,
            player,
            cost_ctx: &cost_ctx,
            candidates: &candidates,
            base_steps: steps,
            base_work: work,
        };
        let mut scratch = SimpleManaScratch::default();
        let edges_before = edges.len();
        let complete_before = self.complete;
        let exhaustive_before = self.exhaustive;
        self.walk_simple_mana(
            &mut plan,
            &initial_remaining,
            AnalysisHandle(0),
            &mut scratch,
            edges,
        )?;
        if crate::state::verifying_memos() {
            let mut ref_enum = Enumeration {
                limit: self.limit.saturating_sub(edges_before),
                work_budget: self.work_budget,
                complete: complete_before,
                exhaustive: exhaustive_before,
                payment_only: self.payment_only,
            };
            let mut ref_edges = Vec::new();
            let choices = payment_choices(position, actions, steps)?;
            for choice in choices {
                if ref_edges.len() >= ref_enum.limit {
                    ref_enum.exhaustive = false;
                    break;
                }
                if super::hypothetical::is_payment_part(&choice) {
                    let Ok(part) = position.payment_part(&choice) else {
                        ref_enum.exhaustive = false;
                        continue;
                    };
                    let Some((child, used)) = ref_enum.step(position, &choice)? else {
                        continue;
                    };
                    let mut next = steps.to_vec();
                    next.push(choice);
                    ref_enum.finish(
                        child,
                        next,
                        work.saturating_add(used),
                        Some((position, steps.len())),
                        &[part],
                        &mut ref_edges,
                    )?;
                }
            }
            let fast_sig: Vec<_> = edges[edges_before..]
                .iter()
                .map(|edge| (&edge.decision, edge.work_used))
                .collect();
            let ref_sig: Vec<_> = ref_edges
                .iter()
                .map(|edge| (&edge.decision, edge.work_used))
                .collect();
            assert_eq!(
                fast_sig, ref_sig,
                "fast simple mana planner disagreed with slow payment walk"
            );
            assert_eq!(
                (self.complete, self.exhaustive),
                (ref_enum.complete, ref_enum.exhaustive),
                "fast simple mana planner flags disagreed with slow payment walk"
            );
        }
        Ok(true)
    }

    fn walk_simple_mana(
        &mut self,
        plan: &mut SimpleManaWalk<'_>,
        remaining: &[crate::state::ManaRequirement],
        floor: AnalysisHandle,
        scratch: &mut SimpleManaScratch,
        edges: &mut Vec<SimulationDecisionEdge>,
    ) -> Result<(), SimulationError> {
        let depth_steps = plan.base_steps.len() + scratch.staged.len();
        if depth_steps >= MAX_DECISION_STEPS {
            self.exhaustive = false;
            return Ok(());
        }
        if remaining.is_empty() {
            if edges.len() >= self.limit {
                self.exhaustive = false;
                return Ok(());
            }
            let parts: Vec<_> = scratch
                .staged
                .iter()
                .map(|&idx| crate::game::PaymentPart::Source(plan.candidates[idx].activation))
                .collect();
            let Ok(pay) = plan.position.payment_action(plan.player, &parts) else {
                self.exhaustive = false;
                return Ok(());
            };
            let Some((child, commit_used)) = self.step(plan.position, &pay)? else {
                return Ok(());
            };
            let mut next = plan.base_steps.to_vec();
            next.push(pay);
            let total_work = plan
                .base_work
                .saturating_add(u32::try_from(scratch.staged.len()).unwrap_or(u32::MAX))
                .saturating_add(commit_used);
            if self.payment_only {
                edges.push(SimulationDecisionEdge {
                    decision: SimulationDecision { steps: next },
                    position: Some(Box::new(child)),
                    work_used: total_work,
                });
            } else {
                self.finish(child, next, total_work, None, &[], edges)?;
            }
            return Ok(());
        }
        let mut seen_groups = 0_u64;
        for (idx, cand) in plan.candidates.iter().enumerate() {
            if scratch.used_objects.contains(&cand.object) {
                continue;
            }
            let first_in_group = match cand.group {
                Some(group) => {
                    let bit = 1_u64 << group;
                    let fresh = (seen_groups & bit) == 0;
                    seen_groups |= bit;
                    fresh
                }
                None => true,
            };
            if !first_in_group || cand.handle < floor {
                continue;
            }
            if !pays_something_req(cand.unit.kind, remaining) {
                continue;
            }
            if edges.len() >= self.limit {
                self.exhaustive = false;
                return Ok(());
            }
            scratch.staged.push(idx);
            scratch.used_objects.push(cand.object);
            scratch.pool.push(cand.unit.clone());
            let next_remaining = plan.cost_ctx.remaining(&scratch.pool);
            self.walk_simple_mana(plan, &next_remaining, cand.handle, scratch, edges)?;
            scratch.pool.pop();
            scratch.used_objects.pop();
            scratch.staged.pop();
        }
        Ok(())
    }

    /// Analytically enumerates a simple hand spell cast (`Cast(source)` ->
    /// optional `ChooseTarget(t)` -> `Pay(selection)`) directly from `position`
    /// and `context` without forking or committing any intermediate states.
    fn resolve_simple_mana_candidates(
        position: &HypotheticalPosition,
        context: &Context,
        player: vizier_core::PlayerId,
        sources: Vec<(crate::ManaAbilityActivation, crate::state::ManaUnit)>,
    ) -> Result<Option<Vec<SimpleManaCandidate>>, SimulationError> {
        let mut candidates = Vec::with_capacity(sources.len());
        for (activation, unit) in sources {
            let Ok(handle) = context.bound_object(activation.source) else {
                return Ok(None);
            };
            candidates.push(SimpleManaCandidate {
                handle,
                object: activation.source,
                activation,
                unit,
                group: None,
            });
        }
        candidates.sort_by(|left, right| {
            (
                left.handle,
                left.activation.ability_ordinal,
                left.activation.mana_kind,
            )
                .cmp(&(
                    right.handle,
                    right.activation.ability_ordinal,
                    right.activation.mana_kind,
                ))
        });
        let source_actions: Vec<SimulationAction> = candidates
            .iter()
            .map(|cand| SimulationAction {
                player,
                kind: SimulationActionKind::PaySource {
                    source: cand.handle,
                    ordinal: cand.activation.ability_ordinal,
                    mana: cand.activation.mana_kind,
                    sacrifice: None,
                    counters_removed: None,
                    accepted: None,
                },
            })
            .collect();
        let (group_ids, group_count) =
            position.basic_payment_source_group_ids_in_context(context, &source_actions)?;
        if group_count > 64 {
            return Ok(None);
        }
        for (cand, group) in candidates.iter_mut().zip(group_ids) {
            cand.group = group;
        }
        Ok(Some(candidates))
    }

    fn select_simple_target_branches(
        position: &HypotheticalPosition,
        context: &Context,
        player: vizier_core::PlayerId,
        subject: crate::game::in_flight::InFlightSubject,
        group: &crate::game::PendingTargetGroup,
        unique_source_handle: Option<AnalysisHandle>,
        lazy_classes: &mut Option<std::collections::BTreeMap<AnalysisHandle, vizier_core::Hash256>>,
    ) -> Option<Vec<(super::SimulationTarget, crate::Target)>> {
        let engine = &position.engine;
        let outcomes = if position.prune_targets {
            super::simulation_target_outcome::target_outcomes_for_subject(
                engine,
                player,
                subject,
                std::slice::from_ref(group),
            )
        } else {
            std::collections::BTreeMap::new()
        };
        let wasted_on_own = match outcomes.get(&group.id) {
            Some(super::simulation_target_outcome::TargetOutcome::Harms) => Some(true),
            Some(super::simulation_target_outcome::TargetOutcome::Helps) => Some(false),
            Some(super::simulation_target_outcome::TargetOutcome::Either) | None => None,
        };
        let mut mapped = Vec::with_capacity(group.legal_targets.len());
        for &raw_target in &group.legal_targets {
            let sim_target = match raw_target {
                crate::Target::Player(p) => super::SimulationTarget::Player(p),
                crate::Target::Object(obj) => {
                    let handle = context.bound_object(obj).ok()?;
                    super::SimulationTarget::Card(handle)
                }
            };
            mapped.push((raw_target, sim_target));
        }
        let surviving: Vec<(crate::Target, super::SimulationTarget)> =
            if let Some(wasted) = wasted_on_own {
                let query = engine.rules_query();
                let kept: Vec<_> = mapped
                    .iter()
                    .filter(|(raw, _)| {
                        let controller = match *raw {
                            crate::Target::Player(p) => Some(p),
                            crate::Target::Object(obj) => query.controller(obj),
                        };
                        controller.is_none_or(|ctrl| (ctrl == player) != wasted)
                    })
                    .cloned()
                    .collect();
                if kept.is_empty() { mapped } else { kept }
            } else {
                mapped
            };
        let classes = if group.legal_targets.len() > 1 {
            Some(lazy_classes.get_or_insert_with(|| {
                super::simulation_actions::permanent_classes_for_context(engine, context)
            }))
        } else {
            None
        };
        let mut seen_classes = BTreeSet::new();
        let mut chosen_targets = Vec::with_capacity(surviving.len());
        for (raw, sim) in surviving {
            let keep = match (&sim, &classes) {
                (super::SimulationTarget::Card(handle), _)
                    if unique_source_handle == Some(*handle) =>
                {
                    true
                }
                (super::SimulationTarget::Card(handle), Some(classes)) => classes
                    .get(handle)
                    .copied()
                    .is_none_or(|class| seen_classes.insert(class)),
                _ => true,
            };
            if keep {
                chosen_targets.push((sim, raw));
            }
        }
        chosen_targets.sort_by(|left, right| left.0.cmp(&right.0));
        Some(chosen_targets)
    }

    /// Emitted edges carry `position: None` and are executed only if search
    /// selects them. Returns `Ok(true)` when handled.
    fn try_defer_simple_cast(
        &mut self,
        position: &HypotheticalPosition,
        context: &Context,
        source: AnalysisHandle,
        cast_action: &SimulationAction,
        lazy_classes: &mut Option<std::collections::BTreeMap<AnalysisHandle, vizier_core::Hash256>>,
        edges: &mut Vec<SimulationDecisionEdge>,
    ) -> Result<bool, SimulationError> {
        let player = cast_action.player;
        let Ok(object) = context.object(source) else {
            return Ok(false);
        };
        let engine = &position.engine;
        let Some(spec) = engine.prepare_simple_hand_cast(player, object) else {
            return Ok(false);
        };
        let Some(candidates) =
            Self::resolve_simple_mana_candidates(position, context, player, spec.sources)?
        else {
            return Ok(false);
        };
        let branches: Vec<(
            Option<super::SimulationTarget>,
            crate::game::payment::SimplePaymentCostContext,
            Vec<crate::state::ManaRequirement>,
        )> = if let Some(group) = &spec.target_group {
            let Some(chosen_targets) = Self::select_simple_target_branches(
                position,
                context,
                player,
                spec.subject,
                group,
                None,
                lazy_classes,
            ) else {
                return Ok(false);
            };
            let mut result = Vec::with_capacity(chosen_targets.len());
            for (sim_target, raw_target) in chosen_targets {
                let mut choices = crate::state::StackChoices::default();
                choices.target_groups.push(crate::state::TargetGroup {
                    occurrence: crate::state::TargetOccurrenceId(u64::from(group.id)),
                    restriction: crate::state::TargetSpecId(group.id),
                    targets: vec![match raw_target {
                        crate::Target::Player(p) => crate::state::TargetRef::Player(p),
                        crate::Target::Object(obj) => crate::state::TargetRef::Object(obj),
                    }],
                });
                if engine.flagbearer_target_selection_is_legal(
                    spec.subject,
                    player,
                    player,
                    std::slice::from_ref(group),
                    &choices,
                ) != Ok(true)
                {
                    return Ok(false);
                }
                let Some(cost_ctx) =
                    engine.simple_cast_payment_cost_context(player, spec.subject, &choices)
                else {
                    return Ok(false);
                };
                let initial_remaining = cost_ctx.remaining(&[]);
                if initial_remaining.is_empty()
                    || !candidates
                        .iter()
                        .any(|cand| pays_something_req(cand.unit.kind, &initial_remaining))
                {
                    return Ok(false);
                }
                result.push((Some(sim_target), cost_ctx, initial_remaining));
            }
            result
        } else {
            let empty = crate::state::StackChoices::default();
            let Some(cost_ctx) =
                engine.simple_cast_payment_cost_context(player, spec.subject, &empty)
            else {
                return Ok(false);
            };
            let initial_remaining = cost_ctx.remaining(&[]);
            if initial_remaining.is_empty()
                || !candidates
                    .iter()
                    .any(|cand| pays_something_req(cand.unit.kind, &initial_remaining))
            {
                return Ok(false);
            }
            vec![(None, cost_ctx, initial_remaining)]
        };
        if branches.is_empty() {
            return Ok(false);
        }
        // Snapshot edges/flags so we can bail out cleanly if any branch
        // turns out unaffordable (which eager enumeration treats as Illegal).
        let edges_before = edges.len();
        let complete_before = self.complete;
        let exhaustive_before = self.exhaustive;
        let mut scratch = SimpleManaScratch::default();
        for (target_opt, cost_ctx, initial_remaining) in &branches {
            if edges.len() >= self.limit {
                self.exhaustive = false;
                break;
            }
            let branch_start = edges.len();
            let mut base_steps = Vec::with_capacity(if target_opt.is_some() { 2 } else { 1 });
            base_steps.push(cast_action.clone());
            if let Some(target) = target_opt {
                base_steps.push(SimulationAction {
                    player,
                    kind: SimulationActionKind::ChooseTarget(target.clone()),
                });
            }
            self.walk_simple_mana_deferred(
                player,
                cost_ctx,
                &candidates,
                &base_steps,
                initial_remaining,
                AnalysisHandle(0),
                &mut scratch,
                edges,
            );
            // If a target branch produced zero plans (unaffordable after
            // target-specific cost increase), revert and let eager path handle
            // the rejection and flags exactly.
            if edges.len() == branch_start && edges.len() < self.limit {
                edges.truncate(edges_before);
                self.complete = complete_before;
                self.exhaustive = exhaustive_before;
                return Ok(false);
            }
        }
        if crate::state::verifying_memos() {
            let mut ref_enum = Enumeration {
                limit: self.limit.saturating_sub(edges_before),
                work_budget: self.work_budget,
                complete: complete_before,
                exhaustive: exhaustive_before,
                payment_only: false,
            };
            let mut ref_edges = Vec::new();
            if let Some((child, work)) = ref_enum.step(position, cast_action)? {
                ref_enum.finish(
                    child,
                    vec![cast_action.clone()],
                    work,
                    None,
                    &[],
                    &mut ref_edges,
                )?;
            }
            let fast_decisions: Vec<_> =
                edges[edges_before..].iter().map(|e| &e.decision).collect();
            let ref_decisions: Vec<_> = ref_edges.iter().map(|e| &e.decision).collect();
            assert_eq!(
                fast_decisions, ref_decisions,
                "deferred analytical cast planner disagreed with eager enumeration"
            );
            assert_eq!(
                (self.complete, self.exhaustive),
                (ref_enum.complete, ref_enum.exhaustive),
                "deferred analytical cast planner flags disagreed with eager enumeration"
            );
        }
        Ok(true)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "analytical activation deferral borrows root context and lazy class cache"
    )]
    fn try_defer_simple_activation(
        &mut self,
        position: &HypotheticalPosition,
        context: &Context,
        source: AnalysisHandle,
        ordinal: u32,
        activate_action: &SimulationAction,
        lazy_classes: &mut Option<std::collections::BTreeMap<AnalysisHandle, vizier_core::Hash256>>,
        edges: &mut Vec<SimulationDecisionEdge>,
    ) -> Result<bool, SimulationError> {
        // The batch owns the contexts contiguously until the branches are consumed.
        #[expect(
            clippy::large_enum_variant,
            reason = "Avoid a heap allocation for every paid target in the branch list"
        )]
        enum ActivationBranch {
            Free(Option<super::SimulationTarget>),
            Paid(
                Option<super::SimulationTarget>,
                crate::game::payment::SimplePaymentCostContext,
                Vec<crate::state::ManaRequirement>,
            ),
        }

        let player = activate_action.player;
        let Ok(object) = context.object(source) else {
            return Ok(false);
        };
        let engine = &position.engine;
        let activation = crate::AbilityActivation {
            source: object,
            ability_ordinal: ordinal,
        };
        let Some(spec) = engine.prepare_simple_activated_ability(player, activation) else {
            return Ok(false);
        };
        let candidates = if spec.free {
            Vec::new()
        } else {
            let Some(candidates) =
                Self::resolve_simple_mana_candidates(position, context, player, spec.sources)?
            else {
                return Ok(false);
            };
            candidates
        };

        let branches: Vec<ActivationBranch> = if let Some(group) = &spec.target_group {
            let Some(chosen_targets) = Self::select_simple_target_branches(
                position,
                context,
                player,
                spec.subject,
                group,
                Some(source),
                lazy_classes,
            ) else {
                return Ok(false);
            };
            let mut result = Vec::with_capacity(chosen_targets.len());
            for (sim_target, raw_target) in chosen_targets {
                let mut choices = crate::state::StackChoices::default();
                choices.target_groups.push(crate::state::TargetGroup {
                    occurrence: crate::state::TargetOccurrenceId(u64::from(group.id)),
                    restriction: crate::state::TargetSpecId(group.id),
                    targets: vec![match raw_target {
                        crate::Target::Player(p) => crate::state::TargetRef::Player(p),
                        crate::Target::Object(obj) => crate::state::TargetRef::Object(obj),
                    }],
                });
                if engine.flagbearer_target_selection_is_legal(
                    spec.subject,
                    player,
                    player,
                    std::slice::from_ref(group),
                    &choices,
                ) != Ok(true)
                    || engine
                        .validate_in_flight_choices(spec.subject, player, &choices)
                        .is_err()
                {
                    return Ok(false);
                }
                if spec.free {
                    if !engine.subject_cost_is_free(player, spec.subject, &choices) {
                        return Ok(false);
                    }
                    result.push(ActivationBranch::Free(Some(sim_target)));
                } else {
                    let Some(cost_ctx) = engine.simple_activation_payment_cost_context(
                        player,
                        spec.subject,
                        &choices,
                    ) else {
                        return Ok(false);
                    };
                    let initial_remaining = cost_ctx.remaining(&[]);
                    if initial_remaining.is_empty()
                        || !candidates
                            .iter()
                            .any(|cand| pays_something_req(cand.unit.kind, &initial_remaining))
                    {
                        return Ok(false);
                    }
                    result.push(ActivationBranch::Paid(
                        Some(sim_target),
                        cost_ctx,
                        initial_remaining,
                    ));
                }
            }
            result
        } else if spec.free {
            vec![ActivationBranch::Free(None)]
        } else {
            let empty = crate::state::StackChoices::default();
            let Some(cost_ctx) =
                engine.simple_activation_payment_cost_context(player, spec.subject, &empty)
            else {
                return Ok(false);
            };
            let initial_remaining = cost_ctx.remaining(&[]);
            if initial_remaining.is_empty()
                || !candidates
                    .iter()
                    .any(|cand| pays_something_req(cand.unit.kind, &initial_remaining))
            {
                return Ok(false);
            }
            vec![ActivationBranch::Paid(None, cost_ctx, initial_remaining)]
        };

        if branches.is_empty() {
            return Ok(false);
        }
        let edges_before = edges.len();
        let complete_before = self.complete;
        let exhaustive_before = self.exhaustive;
        let mut scratch = SimpleManaScratch::default();
        for branch in &branches {
            if edges.len() >= self.limit {
                self.exhaustive = false;
                break;
            }
            match branch {
                ActivationBranch::Free(target_opt) => {
                    let mut steps = Vec::with_capacity(if target_opt.is_some() { 2 } else { 1 });
                    steps.push(activate_action.clone());
                    if let Some(target) = target_opt {
                        steps.push(SimulationAction {
                            player,
                            kind: SimulationActionKind::ChooseTarget(target.clone()),
                        });
                    }
                    edges.push(SimulationDecisionEdge {
                        decision: SimulationDecision { steps },
                        position: None,
                        work_used: 0,
                    });
                }
                ActivationBranch::Paid(target_opt, cost_ctx, initial_remaining) => {
                    let branch_start = edges.len();
                    let mut base_steps =
                        Vec::with_capacity(if target_opt.is_some() { 2 } else { 1 });
                    base_steps.push(activate_action.clone());
                    if let Some(target) = target_opt {
                        base_steps.push(SimulationAction {
                            player,
                            kind: SimulationActionKind::ChooseTarget(target.clone()),
                        });
                    }
                    self.walk_simple_mana_deferred(
                        player,
                        cost_ctx,
                        &candidates,
                        &base_steps,
                        initial_remaining,
                        AnalysisHandle(0),
                        &mut scratch,
                        edges,
                    );
                    if edges.len() == branch_start && edges.len() < self.limit {
                        edges.truncate(edges_before);
                        self.complete = complete_before;
                        self.exhaustive = exhaustive_before;
                        return Ok(false);
                    }
                }
            }
        }
        if crate::state::verifying_memos() {
            let mut ref_enum = Enumeration {
                limit: self.limit.saturating_sub(edges_before),
                work_budget: self.work_budget,
                complete: complete_before,
                exhaustive: exhaustive_before,
                payment_only: false,
            };
            let mut ref_edges = Vec::new();
            if let Some((child, work)) = ref_enum.step(position, activate_action)? {
                ref_enum.finish(
                    child,
                    vec![activate_action.clone()],
                    work,
                    None,
                    &[],
                    &mut ref_edges,
                )?;
            }
            let fast_decisions: Vec<_> =
                edges[edges_before..].iter().map(|e| &e.decision).collect();
            let ref_decisions: Vec<_> = ref_edges.iter().map(|e| &e.decision).collect();
            assert_eq!(
                fast_decisions, ref_decisions,
                "deferred analytical activation planner disagreed with eager enumeration"
            );
            assert_eq!(
                (self.complete, self.exhaustive),
                (ref_enum.complete, ref_enum.exhaustive),
                "deferred analytical activation planner flags disagreed with eager enumeration"
            );
        }
        Ok(true)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "recursive simple mana walk over borrowed planning state"
    )]
    fn walk_simple_mana_deferred(
        &mut self,
        player: vizier_core::PlayerId,
        cost_ctx: &crate::game::payment::SimplePaymentCostContext,
        candidates: &[SimpleManaCandidate],
        base_steps: &[SimulationAction],
        remaining: &[crate::state::ManaRequirement],
        floor: AnalysisHandle,
        scratch: &mut SimpleManaScratch,
        edges: &mut Vec<SimulationDecisionEdge>,
    ) {
        walk_simple_mana_deferred_into(
            self.limit,
            &mut self.exhaustive,
            player,
            cost_ctx,
            candidates,
            base_steps,
            remaining,
            floor,
            scratch,
            edges,
        );
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "recursive simple mana walk over borrowed planning state"
)]
pub(super) fn walk_simple_mana_deferred_into(
    limit: usize,
    exhaustive: &mut bool,
    player: vizier_core::PlayerId,
    cost_ctx: &crate::game::payment::SimplePaymentCostContext,
    candidates: &[SimpleManaCandidate],
    base_steps: &[SimulationAction],
    remaining: &[crate::state::ManaRequirement],
    floor: AnalysisHandle,
    scratch: &mut SimpleManaScratch,
    edges: &mut Vec<SimulationDecisionEdge>,
) {
    let depth_steps = base_steps.len() + scratch.staged.len();
    if depth_steps >= MAX_DECISION_STEPS {
        *exhaustive = false;
        return;
    }
    if remaining.is_empty() {
        if edges.len() >= limit {
            *exhaustive = false;
            return;
        }
        let mut selection = super::SimulationPaymentSelection::default();
        selection.sources.reserve(scratch.staged.len());
        for &idx in &scratch.staged {
            let cand = &candidates[idx];
            selection.sources.push(super::SimulationManaActivation {
                source: cand.handle,
                ordinal: cand.activation.ability_ordinal,
                mana: cand.activation.mana_kind,
                sacrifice: None,
                counters_removed: None,
            });
        }
        let mut next = Vec::with_capacity(base_steps.len() + 1);
        next.extend_from_slice(base_steps);
        next.push(SimulationAction {
            player,
            kind: SimulationActionKind::Pay(selection),
        });
        edges.push(SimulationDecisionEdge {
            decision: SimulationDecision { steps: next },
            position: None,
            work_used: 0,
        });
        return;
    }
    let mut seen_groups = 0_u64;
    for (idx, cand) in candidates.iter().enumerate() {
        if scratch.used_objects.contains(&cand.object) {
            continue;
        }
        let first_in_group = match cand.group {
            Some(group) => {
                let bit = 1_u64 << group;
                let fresh = (seen_groups & bit) == 0;
                seen_groups |= bit;
                fresh
            }
            None => true,
        };
        if !first_in_group || cand.handle < floor {
            continue;
        }
        if !pays_something_req(cand.unit.kind, remaining) {
            continue;
        }
        if edges.len() >= limit {
            *exhaustive = false;
            return;
        }
        scratch.staged.push(idx);
        scratch.used_objects.push(cand.object);
        scratch.pool.push(cand.unit.clone());
        let next_remaining = cost_ctx.remaining(&scratch.pool);
        walk_simple_mana_deferred_into(
            limit,
            exhaustive,
            player,
            cost_ctx,
            candidates,
            base_steps,
            &next_remaining,
            cand.handle,
            scratch,
            edges,
        );
        scratch.pool.pop();
        scratch.used_objects.pop();
        scratch.staged.pop();
    }
}

#[derive(Default)]
pub(super) struct SimpleManaScratch {
    pub(super) staged: Vec<usize>,
    pub(super) used_objects: Vec<vizier_core::ObjectId>,
    pub(super) pool: Vec<crate::state::ManaUnit>,
}

pub(super) struct SimpleManaCandidate {
    pub(super) handle: AnalysisHandle,
    pub(super) object: vizier_core::ObjectId,
    pub(super) activation: crate::ManaAbilityActivation,
    pub(super) unit: crate::state::ManaUnit,
    pub(super) group: Option<usize>,
}

struct SimpleManaWalk<'a> {
    position: &'a HypotheticalPosition,
    player: vizier_core::PlayerId,
    cost_ctx: &'a crate::game::payment::SimplePaymentCostContext,
    candidates: &'a [SimpleManaCandidate],
    base_steps: &'a [SimulationAction],
    base_work: u32,
}

const fn color_mana_kind(color: crate::state::Color) -> ManaKind {
    match color {
        crate::state::Color::White => ManaKind::White,
        crate::state::Color::Blue => ManaKind::Blue,
        crate::state::Color::Black => ManaKind::Black,
        crate::state::Color::Red => ManaKind::Red,
        crate::state::Color::Green => ManaKind::Green,
    }
}

pub(super) fn pays_something_req(
    kind: ManaKind,
    remaining: &[crate::state::ManaRequirement],
) -> bool {
    use crate::state::ManaRequirement;
    remaining.iter().any(|requirement| match *requirement {
        ManaRequirement::Generic(_) | ManaRequirement::Snow(_) => true,
        ManaRequirement::Colored(color, _) => color_mana_kind(color) == kind,
        ManaRequirement::Hybrid(first, second, _) => {
            color_mana_kind(first) == kind || color_mana_kind(second) == kind
        }
        ManaRequirement::Colorless(_) => kind == ManaKind::Colorless,
    })
}

/// The choices at a payment prompt: floating mana first, one unit per class
/// in nondecreasing pool order; then, once no floating mana can pay what
/// remains, one source per certified class, in nondecreasing handle order
/// over the plan, only while something remains to pay; every sacrifice; and
/// the commit once it is offered.
fn payment_choices(
    position: &HypotheticalPosition,
    actions: &[SimulationAction],
    steps: &[SimulationAction],
) -> Result<Vec<SimulationAction>, SimulationError> {
    let context = Context::new(position, position.actor())?;
    let remaining: &[crate::VisibleManaRequirement] = context
        .view
        .payment
        .as_ref()
        .map_or(&[], |payment| payment.remaining.as_slice());
    let sources = actions
        .iter()
        .filter(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
        .cloned()
        .collect::<Vec<_>>();
    let mut omitted = BTreeSet::new();
    if let Some(options) = position.basic_payment_options_in_context(&context, &sources)? {
        for group in options.groups {
            omitted.extend(group.actions.into_iter().skip(1));
        }
    }
    let floor = steps
        .iter()
        .filter_map(|step| match step.kind {
            SimulationActionKind::PaySource { source, .. } => Some(source),
            _ => None,
        })
        .max()
        .unwrap_or(AnalysisHandle(0));
    // Floating mana is chosen before any source, one unit at a time in
    // nondecreasing pool order, and of units a payment cannot tell apart --
    // one kind, snow or not, one restriction -- only the first still
    // offered: one set of floating mana is one plan, whatever order or
    // unit it was named in. A source is walked only once no floating mana
    // can pay what remains, as auto-pay spends it: floating mana empties
    // as the step ends and an untapped source keeps its mana, and a loop
    // floating more each turn around offered a source for every mana of
    // every payment -- Basalt Monolith's untap four ways where it had one,
    // which took tutorial-23 from four seconds to four minutes. A plan
    // that keeps floating mana for a later cost only it can pay is not
    // read. Special payment is likewise a boundary after floating mana.
    let after_source = steps.iter().any(|step| {
        matches!(
            step.kind,
            SimulationActionKind::PaySource { .. } | SimulationActionKind::PaySpecial(_)
        )
    });
    let after_ordinary_source = steps
        .iter()
        .any(|step| matches!(step.kind, SimulationActionKind::PaySource { .. }));
    let floating_floor = steps
        .iter()
        .filter_map(|step| match step.kind {
            SimulationActionKind::SpendFloating(unit) => Some(unit),
            _ => None,
        })
        .max()
        .unwrap_or(0);
    let mut floating_classes = BTreeSet::new();
    let floating: BTreeSet<u32> = context
        .view
        .payment
        .as_ref()
        .map_or(&[][..], |payment| payment.floating.as_slice())
        .iter()
        .filter(|offer| !after_source && offer.unit >= floating_floor)
        .filter(|offer| {
            floating_classes.insert((offer.kind, offer.snow, offer.restriction.clone()))
        })
        .map(|offer| offer.unit)
        .collect();
    let output = |source: AnalysisHandle,
                  ordinal: u32,
                  mana: Option<crate::state::ManaPick>,
                  counters_removed| {
        let object = context.object(source).ok()?;
        position
            .engine
            .mana_unit(crate::ManaAbilityActivation {
                source: object,
                ability_ordinal: ordinal,
                mana_kind: mana,
                counters_removed,
                sacrifice: None,
            })
            .map(|unit| unit.kind)
    };
    Ok(actions
        .iter()
        .filter(|action| match action.kind {
            SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                counters_removed,
                ref accepted,
                sacrifice,
            } => {
                floating.is_empty()
                    && (sacrifice.is_some()
                        || accepted.as_ref().is_some_and(|choices| !choices.is_empty())
                        || pays_something(
                            output(source, ordinal, mana, counters_removed),
                            remaining,
                        ))
                    && source >= floor
                    && !omitted.contains(*action)
            }
            SimulationActionKind::PaySpecial(_) => !remaining.is_empty() && !after_ordinary_source,
            SimulationActionKind::SacrificeForPayment(_)
            | SimulationActionKind::RemoveCounterForPayment(_)
            | SimulationActionKind::CommitPayment => true,
            SimulationActionKind::SpendFloating(unit) => floating.contains(&unit),
            _ => {
                !is_cancel(action) && !matches!(action.kind, SimulationActionKind::PaySource { .. })
            }
        })
        .cloned()
        .collect())
}

/// Whether mana of `kind` can pay any of what remains. A source that can
/// pay nothing remaining would only float its mana, which a standalone
/// activation does; a source with a choice of outputs may pay anything.
fn pays_something(kind: Option<ManaKind>, remaining: &[crate::VisibleManaRequirement]) -> bool {
    use crate::VisibleManaRequirementKind as Requirement;
    let Some(kind) = kind else {
        return !remaining.is_empty();
    };
    remaining.iter().any(|requirement| {
        matches!(requirement.kind, Requirement::Generic | Requirement::Snow)
            || requirement.kind.can_be_paid_by(kind)
    })
}

/// Whether a spell or ability on the stack targets `source`.
fn targeted_on_stack(context: &Context, source: AnalysisHandle) -> bool {
    context
        .view
        .stack
        .iter()
        .flat_map(|object| &object.targets)
        .any(|target| {
            matches!(target, crate::VisibleTarget::Handle(handle)
                if context.handle(*handle).ok() == Some(source))
        })
}

fn is_cancel(action: &SimulationAction) -> bool {
    matches!(
        action.kind,
        SimulationActionKind::CancelPayment
            | SimulationActionKind::CancelTarget
            | SimulationActionKind::CancelChoice
    )
}
