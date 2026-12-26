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
    pub position: Option<HypotheticalPosition>,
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
            Some(position) => Ok(Some((position.clone(), self.work_used))),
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
            .as_ref()
            .map(crate::game::combat_blocker_count::AttackIndex::new);
        own.iter().any(|object| {
            super::super::combat_attack_payment::attack_may_cost_mana(engine, actor, *object)
                || attacks.as_ref().is_some_and(|index| {
                    index
                        .groups()
                        .any(|members| engine.paid_block_cost(*object, members).generic > 0)
                })
        })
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
    pub fn advance_decision(
        &self,
        decision: &SimulationDecision,
        work_budget: u32,
    ) -> Result<Option<(Self, u32)>, SimulationError> {
        let mut position = self.clone();
        let mut used = 0_u32;
        for step in &decision.steps {
            let remaining = work_budget.saturating_sub(used);
            if remaining == 0 {
                return Ok(None);
            }
            match position.fork_after(step, remaining)? {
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
        self.enumerate_decisions(limit, work_budget, false)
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
        self.enumerate_decisions(limit, work_budget, true)
    }

    fn enumerate_decisions(
        &self,
        limit: usize,
        work_budget: u32,
        quiet: bool,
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
            let declarations_cost = self.declarations_may_cost();
            let mut played = BTreeSet::new();
            let mut declines = Vec::new();
            let mut announced = false;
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
                position: Some(position),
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
        for choice in choices {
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
            let (from, mut next, choice) = match (prompt, &choice.kind) {
                (Some((asked, reached)), SimulationActionKind::CommitPayment) => {
                    let Ok(pay) = asked.payment_action(choice.player, parts) else {
                        self.exhaustive = false;
                        continue;
                    };
                    (asked, steps[..reached].to_vec(), pay)
                }
                _ => (&position, steps.clone(), choice),
            };
            let Some((child, used)) = self.step(from, &choice)? else {
                continue;
            };
            next.push(choice);
            if self.payment_only {
                edges.push(SimulationDecisionEdge {
                    decision: SimulationDecision { steps: next },
                    position: Some(child),
                    work_used: work.saturating_add(used),
                });
                continue;
            }
            self.finish(child, next, work.saturating_add(used), None, &[], edges)?;
        }
        Ok(())
    }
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
    if let Some(options) = position.basic_payment_options(&sources)? {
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
