use crate::{BuiltFixture, ComplianceError};
use std::collections::BTreeMap;
use vizier_core::{CheckedI64, ClientCommandId, ObjectId, PlayerId};
use vizier_magic::state::ObjectLineageId;
use vizier_magic::{
    AbilityActivation, BlockAssignment, CombatDamageChoice, CombatDamageTarget, MagicCommand,
    MagicEngine, MagicOutcome, ManaPaymentChoice, Target, VisibleActionKind,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;
#[path = "execute_activation_choices.rs"]
mod activation_choices;
#[path = "execute_activation_offer_probe.rs"]
mod activation_offer_probe;
#[path = "execute_attack_defenders.rs"]
mod attack_defenders;
#[path = "execute_cast_group.rs"]
mod cast_group;
#[path = "execute_cast_mode_groups.rs"]
mod cast_mode_groups;
#[cfg(test)]
pub(crate) use cast_mode_groups::assert_sequential_cast_modes_consume_distinct_groups;
#[path = "execute_cast_offer_probe.rs"]
mod cast_offer_probe;
#[cfg(test)]
#[path = "execute_modal_keyword_packet_tests.rs"]
mod modal_keyword_packet_tests;
#[path = "execute_player_view.rs"]
mod player_view;
#[cfg(test)]
#[path = "execute_sneak_modal_tests.rs"]
mod sneak_modal_tests;
pub use player_view::{ExecutionPath, PlayerViewSession};
#[path = "execute_basic_land_type.rs"]
mod basic_land_type;
#[path = "execute_card_name_choice.rs"]
mod card_name_choice;
#[path = "execute_cast_spell.rs"]
mod cast_spell;
#[path = "execute_cast_target.rs"]
mod cast_target;
#[path = "execute_cast_teamwork.rs"]
mod cast_teamwork;
#[path = "execute_combat_progress.rs"]
mod combat_progress;
#[path = "execute_component_choice.rs"]
mod component_choice;
#[path = "execute_created.rs"]
mod created;
#[path = "execute_damage_order.rs"]
mod damage_order;
#[path = "execute_cast_kicker.rs"]
mod execute_cast_kicker;
#[path = "execute_game_control.rs"]
mod game_control;
#[path = "execute_gift.rs"]
mod gift;
#[path = "execute_group_choice.rs"]
mod group_choice;
#[path = "execute_mana_ability.rs"]
mod mana_ability;
#[path = "execute_mana_choice.rs"]
mod mana_choice;
#[path = "execute_mode_choice.rs"]
mod mode_choice;
#[path = "execute_object_choice.rs"]
mod object_choice;
#[path = "execute_outcome.rs"]
mod outcome;
#[path = "execute_replicate.rs"]
mod replicate;
use outcome::{action_outcome, committed, terminal_replay_covers_fixture};
#[path = "execute_payment.rs"]
mod payment;
#[path = "execute_payment_sacrifices.rs"]
mod payment_sacrifices;
#[path = "execute_play.rs"]
mod play;
#[cfg(test)]
#[path = "execute_prefix_test_support.rs"]
pub(crate) mod prefix_test_support;
#[path = "execute_prepared.rs"]
mod prepared;
#[path = "execute_proliferate.rs"]
mod proliferate;
#[path = "execute_replacement_choice.rs"]
mod replacement_choice;
#[path = "execute_settle.rs"]
mod settle;
#[path = "execute_tap_state.rs"]
mod tap_state;
#[path = "execute_target_choice.rs"]
mod target_choice;
#[cfg(test)]
pub(crate) use target_choice::assert_bounded_target_list_contract;
#[path = "execute_text_word.rs"]
mod text_word;
#[path = "execute_trigger_order.rs"]
mod trigger_order;
#[path = "execute_variable_choice.rs"]
mod variable_choice;
#[path = "execute_variable_continuation.rs"]
mod variable_continuation;
const MAXIMUM_AUTOMATIC_COMMANDS: usize = 128;
use mana_choice::first_mana_kind;
pub(super) use outcome::outcome_status;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseCategory {
    Legal,
    Illegal,
}
#[derive(Debug, Clone)]
pub struct ExecutionReport {
    pub category: CaseCategory,
    pub diagnostic: Option<String>,
    pub outcomes: Vec<proto::ActionOutcome>,
    pub replay_checked: bool,
}

pub struct ExecutedFixture {
    pub fixture: BuiltFixture,
    pub report: ExecutionReport,
    pub lineages: BTreeMap<String, ObjectLineageId>,
}

/// Executes typed compliance actions through the production command API.
///
/// # Errors
///
/// Returns invalid, unsupported, or engine-fault categories. A normal rules
/// rejection is returned as an illegal report instead of an error.
pub fn execute_fixture(
    fixture: BuiltFixture,
    input: &proto::ComplianceInput,
) -> Result<ExecutedFixture, ComplianceError> {
    execute_fixture_with_path(fixture, input, ExecutionPath::Native)
}

/// Runs the existing corpus through one explicitly selected command boundary.
/// # Errors
/// `PlayerView` export, codec or action-binding gaps fail without native fallback.
pub fn execute_fixture_with_path(
    mut fixture: BuiltFixture,
    input: &proto::ComplianceInput,
    path: ExecutionPath,
) -> Result<ExecutedFixture, ComplianceError> {
    let lineages = fixture
        .objects
        .iter()
        .map(|(alias, object)| {
            let lineage = fixture
                .engine
                .state()
                .objects()
                .get(*object)
                .ok_or_else(|| ComplianceError::fault("fixture object disappeared"))?
                .provenance
                .lineage;
            Ok((alias.clone(), lineage))
        })
        .collect::<Result<BTreeMap<_, _>, ComplianceError>>()?;
    // A successful final directive already checks this exact replay anchor.
    // Checkpoint restoration is not a substitute for that explicit proof.
    let initial =
        (!terminal_replay_covers_fixture(!fixture.engine.batches().is_empty(), &input.actions))
            .then(|| fixture.engine.state().clone());
    let mut driver = Driver::new(fixture.players.clone(), lineages);
    driver.payment_audit.ordered_sources = input.header.as_ref().is_some_and(|header| {
        header
            .tags
            .iter()
            .any(|tag| tag == "boundary:committed-mana-source-order")
    });
    driver.payment_audit.assist_windows = input.header.as_ref().is_some_and(|header| {
        header
            .tags
            .iter()
            .any(|tag| tag == "boundary:assist-mana-window-order")
    });
    let root_order_audit = input.header.as_ref().is_some_and(|header| {
        header
            .tags
            .iter()
            .any(|tag| tag == "boundary:recipient-root-order")
    });
    let (path, cast_offer_probe_index) =
        cast_offer_probe::execution_path(input, root_order_audit, path)?;
    let (path, activation_offer_probe_index) =
        activation_offer_probe::execution_path(input, root_order_audit, path)?;
    driver.player_views = player_view::Boundary::new(
        path,
        &fixture.engine,
        root_order_audit || driver.payment_audit.assist_windows,
    )?;
    // Fixture construction can start an upkeep trigger before the first
    // declarative action.  Retain its projected object-group decision just as
    // a committed command would, so the first action can answer it.
    driver.pending_object_group = fixture.engine.pending_object_group_decision();
    driver.pending_proliferate = fixture.engine.pending_proliferate_decision();
    driver.pending_venture = fixture.engine.pending_venture_decision();
    let mut outcomes = Vec::with_capacity(input.actions.len());
    for (index, action) in input.actions.iter().enumerate() {
        if cast_offer_probe::at_boundary(
            index,
            cast_offer_probe_index,
            action,
            &mut fixture,
            &mut driver,
        )? || activation_offer_probe::at_boundary(
            index,
            activation_offer_probe_index,
            action,
            &mut fixture,
            &mut driver,
        )? {
            // Observe without executing the probed action; still run replay checks.
            continue;
        }
        let next_action = input
            .actions
            .iter()
            .skip(index + 1)
            .find(|next| !matches!(next.kind, Some(proto::action::Kind::Runner(_))));
        let next = next_action.and_then(|action| action.kind.as_ref());
        driver.next_payment = next_action.and_then(|next| match &next.kind {
            Some(proto::action::Kind::ChoosePayment(payment)) => {
                let actor = driver.players.get(next.actor.as_deref()?).copied()?;
                let spends = matches!(
                    payment.choice,
                    Some(proto::choose_payment_action::Choice::Spend(_))
                );
                Some((actor, spends))
            }
            _ => None,
        });
        driver.next_payment_objects =
            next_action.and_then(|action| match action.kind.as_ref()? {
                proto::action::Kind::Choose(choice) => {
                    let Some(proto::value::Kind::List(list)) =
                        choice.value.as_ref().and_then(|value| value.kind.as_ref())
                    else {
                        return None;
                    };
                    let objects = list
                        .values
                        .iter()
                        .map(|value| match &value.kind {
                            Some(proto::value::Kind::Object(alias)) => Some(alias.clone()),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?;
                    Some((
                        driver.players.get(action.actor.as_deref()?).copied()?,
                        objects,
                    ))
                }
                _ => None,
            });
        let paying = action_pays(action)
            || driver.pending_payment.as_ref().is_some_and(|payment| {
                driver.activates_resolution_mana(&fixture.engine, payment, action)
            });
        let mut status = driver.execute(&mut fixture.engine, action, next)?;
        // A payment the action opened that the next action does not answer
        // is paid automatically, as the payer's auto-tapper would; a player
        // may concede rather than pay.
        while matches!(status, ActionStatus::Suspended)
            && !matches!(next, Some(proto::action::Kind::Concede(_)))
            && let Some(payer) = driver
                .pending_payment
                .as_ref()
                .filter(|payment| {
                    !driver.hands_over(&fixture.engine, payment, paying)
                        && !next_action.is_some_and(|action| {
                            driver.activates_resolution_mana(&fixture.engine, payment, action)
                        })
                })
                .map(|payment| payment.authority)
        {
            let auto = proto::ChoosePaymentAction {
                choice: Some(proto::choose_payment_action::Choice::AutoPay(true)),
            };
            status = driver.choose_payment(&mut fixture.engine, payer, &auto, next)?;
        }
        match status {
            ActionStatus::Committed => {
                outcomes.push(action_outcome(index, proto::ActionResult::Committed, None));
            }
            ActionStatus::Cancelled => {
                outcomes.push(action_outcome(index, proto::ActionResult::Cancelled, None));
            }
            ActionStatus::Suspended => {
                outcomes.push(action_outcome(index, proto::ActionResult::Suspended, None));
            }
            ActionStatus::Rejected(reason) => {
                outcomes.push(action_outcome(
                    index,
                    proto::ActionResult::Rejected,
                    Some(reason.clone()),
                ));
                return Ok(ExecutedFixture {
                    fixture,
                    report: ExecutionReport {
                        category: CaseCategory::Illegal,
                        diagnostic: Some(reason),
                        outcomes,
                        replay_checked: false,
                    },
                    lineages: driver.lineages,
                });
            }
        }
    }
    if driver.payment_audit.ordered_sources {
        return Err(ComplianceError::fault(
            "scenario did not prove committed mana source order",
        ));
    }
    if driver.payment_audit.assist_windows {
        return Err(ComplianceError::fault(
            "scenario did not prove Assist mana window order",
        ));
    }
    if let Some(initial) = initial {
        let replayed =
            MagicEngine::production_replay(initial, fixture.engine.batches()).map_err(|error| {
                ComplianceError::fault(format!("production replay failed: {error}"))
            })?;
        if replayed != *fixture.engine.state() {
            return Err(ComplianceError::fault(
                "production replay did not reproduce the live state",
            ));
        }
    }
    Ok(ExecutedFixture {
        fixture,
        report: ExecutionReport {
            category: CaseCategory::Legal,
            diagnostic: None,
            outcomes,
            replay_checked: true,
        },
        lineages: driver.lineages,
    })
}

pub(crate) enum ActionStatus {
    Committed,
    Suspended,
    Cancelled,
    Rejected(String),
}

#[derive(Default)]
struct PaymentAudit {
    ordered_sources: bool,
    assist_windows: bool,
}

struct Driver {
    player_views: player_view::Boundary,
    payment_audit: PaymentAudit,
    players: BTreeMap<String, PlayerId>,
    lineages: BTreeMap<String, ObjectLineageId>,
    next_command: u64,
    pending_variables: Option<vizier_magic::PendingVariableDecision>,
    pending_modes: Option<vizier_magic::PendingModeDecision>,
    pending_object_choice: Option<vizier_magic::PendingObjectChoiceDecision>,
    pending_target_choice: Option<vizier_magic::PendingTargetDecision>,
    staged_target_choices: Option<(vizier_core::DecisionId, Vec<vizier_magic::TargetSelection>)>,
    settle_after_target_choice: bool,
    pending_tap_state: Option<vizier_magic::PendingTapStateDecision>,
    pending_basic_land_type: Option<vizier_magic::PendingBasicLandTypeDecision>,
    pending_text_word: Option<vizier_magic::PendingTextWordDecision>,
    pending_value: Option<vizier_magic::PendingValueDecision>,
    pending_mana_ability: Option<vizier_magic::PendingManaAbilityDecision>,
    pending_payment: Option<vizier_magic::PendingManaPaymentDecision>,
    /// The sources and floating mana a case has named for the pending
    /// payment, by its decision: sent as one payment when the case commits.
    staged_payment: Option<(vizier_core::DecisionId, vizier_magic::PaymentSelection)>,
    pending_replacement: Option<vizier_magic::PendingReplacementDecision>,
    pending_object_group: Option<vizier_magic::PendingObjectGroupDecision>,
    pending_proliferate: Option<vizier_magic::PendingProliferateDecision>,
    pending_venture: Option<vizier_magic::PendingVentureDecision>,
    pending_component: Option<vizier_magic::PendingComponentDecision>,
    pending_discard_placement: Option<vizier_magic::PendingDiscardPlacementDecision>,
    pending_damage_order: Option<vizier_magic::PendingDamageOrderDecision>,
    settle_after_payment: bool,
    /// Who answers the next action when it is a payment, and whether it
    /// names floating mana to spend.
    next_payment: Option<(PlayerId, bool)>,
    next_payment_objects: Option<(PlayerId, Vec<String>)>,
}

impl Driver {
    fn new(
        players: BTreeMap<String, PlayerId>,
        lineages: BTreeMap<String, ObjectLineageId>,
    ) -> Self {
        Self {
            player_views: player_view::Boundary::default(),
            payment_audit: PaymentAudit::default(),
            players,
            lineages,
            next_command: 1,
            pending_variables: None,
            pending_modes: None,
            pending_object_choice: None,
            pending_target_choice: None,
            staged_target_choices: None,
            settle_after_target_choice: false,
            pending_tap_state: None,
            pending_basic_land_type: None,
            pending_text_word: None,
            pending_value: None,
            pending_mana_ability: None,
            pending_payment: None,
            staged_payment: None,
            pending_replacement: None,
            pending_object_group: None,
            pending_proliferate: None,
            pending_venture: None,
            pending_component: None,
            pending_discard_placement: None,
            pending_damage_order: None,
            settle_after_payment: false,
            next_payment: None,
            next_payment_objects: None,
        }
    }

    /// Whether a payment prompt an action opened is left for the next
    /// action. A payment spends floating mana only as chosen, and most cases
    /// float mana without naming which pays, so a prompt is paid
    /// automatically, as a client's auto-tapper would, unless the next
    /// action answers it or attempts payment by the wrong player at resolution.
    /// When floating mana alone
    /// pays it in full, where the engine once committed without asking, one
    /// that names floating mana to spend.
    ///
    /// Once a case pays by hand -- `paying` is a payment action -- it
    /// finishes by hand.
    fn hands_over(
        &self,
        engine: &MagicEngine,
        payment: &vizier_magic::PendingManaPaymentDecision,
        paying: bool,
    ) -> bool {
        (self
            .next_payment_objects
            .as_ref()
            .is_some_and(|(actor, objects)| {
                *actor == payment.authority
                    && !payment.sacrifices.is_empty()
                    && (!objects.is_empty() || !engine.floating_pays_in_full())
                    && (paying
                        || objects.iter().all(|alias| {
                            self.object(engine, alias)
                                .is_ok_and(|object| payment.sacrifices.contains(&object))
                        }))
            }))
            || self.next_payment.is_some_and(|(actor, spends)| {
                (actor != payment.authority
                    && matches!(
                        payment.subject,
                        vizier_magic::PaymentSubject::ResolutionAbility(_)
                    ))
                    || (actor == payment.authority
                        && (paying || spends || !engine.floating_pays_in_full()))
            })
    }

    fn execute(
        &mut self,
        engine: &mut MagicEngine,
        action: &proto::Action,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let Some(kind) = &action.kind else {
            return Err(ComplianceError::invalid("action has no kind"));
        };
        if let proto::action::Kind::Runner(directive) = kind {
            return Self::runner(engine, *directive);
        }
        let actor = action
            .actor
            .as_deref()
            .and_then(|value| self.players.get(value).copied())
            .ok_or_else(|| ComplianceError::invalid("game action has an unknown actor"))?;
        match kind {
            proto::action::Kind::Cast(cast) => self.cast(engine, actor, cast, next),
            proto::action::Kind::Attack(attack) => self.attack(engine, actor, attack, next),
            proto::action::Kind::Play(play) => self.play(engine, actor, play, next),
            proto::action::Kind::BeginCast(cast) => {
                let object = self.object(engine, &cast.object)?;
                self.one(engine, actor, MagicCommand::CastSpell { object })
            }
            proto::action::Kind::KeepOpeningHand(_) => {
                self.game_control(engine, actor, MagicCommand::KeepOpeningHand)
            }
            proto::action::Kind::Mulligan(_) => {
                self.game_control(engine, actor, MagicCommand::Mulligan)
            }
            proto::action::Kind::Concede(_) => {
                self.game_control(engine, actor, MagicCommand::Concede)
            }
            proto::action::Kind::PassPriority(_) => self.pass_priority(engine, actor, next),
            proto::action::Kind::TakeSpecialAction(_) => self.take_special_action(engine, actor),
            proto::action::Kind::DeclareAttackers(action) => {
                self.advance_to_attack_declaration(engine)?;
                if !matches!(self.combat_choice_status(engine), ActionStatus::Committed) {
                    return Ok(ActionStatus::Suspended);
                }
                let command = self.declare_attackers(engine, action)?;
                let defender = self
                    .attack_defender_choices(
                        engine,
                        &action.attackers,
                        action.defender.as_ref(),
                        &action.attacker_defenders,
                    )?
                    .0;
                let status = self.one(engine, actor, command)?;
                let status = self.pay_declaration(engine, status, next)?;
                if matches!(status, ActionStatus::Rejected(_))
                    && self.capture_pending_rule_choice(engine)
                {
                    return Ok(ActionStatus::Suspended);
                }
                if matches!(status, ActionStatus::Committed)
                    && self.suspend_for_committed_choice(engine, next)?
                {
                    return Ok(ActionStatus::Suspended);
                }
                if action.hold || !matches!(status, ActionStatus::Committed) {
                    return Ok(status);
                }
                self.finish_unblocked_combat(engine, actor, defender)?;
                Ok(self.combat_choice_status(engine))
            }
            proto::action::Kind::DeclareBlockers(action) => {
                self.advance_to_blocker_declaration(engine)?;
                let command = self.declare_blockers(engine, action)?;
                let status = self.one(engine, actor, command)?;
                let status = self.pay_declaration(engine, status, next)?;
                self.settle_declared_combat(engine, actor, status, next)
            }
            proto::action::Kind::Block(block) => {
                self.advance_to_blocker_declaration(engine)?;
                let attacker = self.object(engine, &block.attacker)?;
                let blocks = block
                    .blockers
                    .iter()
                    .map(|alias| {
                        Ok(BlockAssignment {
                            blocker: self.object(engine, alias)?,
                            attacker,
                        })
                    })
                    .collect::<Result<Vec<_>, ComplianceError>>()?;
                let status = self.one(engine, actor, MagicCommand::DeclareBlockers { blocks })?;
                let status = self.pay_declaration(engine, status, next)?;
                self.settle_declared_combat(engine, actor, status, next)
            }
            proto::action::Kind::AssignCombatDamage(action) => {
                self.assign_combat_damage(engine, actor, action)
            }
            proto::action::Kind::Activate(action) => self.activate(engine, actor, action, next),
            proto::action::Kind::ChoosePayment(action) => {
                self.choose_payment(engine, actor, action, next)
            }
            proto::action::Kind::ChooseVariables(action) => {
                self.choose_variables(engine, actor, action, next)
            }
            proto::action::Kind::Choose(action) => self.choose(engine, actor, action, next),
            proto::action::Kind::CancelDecision(_) => self.cancel_decision(engine, actor, next),
            proto::action::Kind::ChooseTargets(_) => Err(ComplianceError::unsupported(
                "typed action is not executable in the initial adapter slice",
            )),
            proto::action::Kind::Runner(_) => unreachable!("handled above"),
        }
    }

    fn pass_priority(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let outcome = self.submit_new(engine, actor, MagicCommand::PassPriority)?;
        if matches!(next, Some(proto::action::Kind::Concede(_))) {
            // A concession may interrupt the choice instead of answering it.
            return self.primitive_outcome(outcome);
        }
        let variables = match &outcome {
            MagicOutcome::SuspendedVariables(variables) => Some(variables.clone()),
            MagicOutcome::Committed(_) => engine.pending_variable_decision(),
            _ => None,
        };
        if let Some(variables) = variables {
            if !matches!(
                next,
                Some(
                    proto::action::Kind::ChooseVariables(_)
                        | proto::action::Kind::Choose(_)
                        | proto::action::Kind::CancelDecision(_)
                        | proto::action::Kind::Runner(_)
                )
            ) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for variables with no following variable action",
                ));
            }
            self.pending_variables = Some(variables);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedReplacement(replacement) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for a replacement with no following choice action",
                ));
            }
            self.pending_replacement = Some(replacement);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedDamageOrder(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for damage replacement choice with no following choice action",
                ));
            }
            self.pending_damage_order = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedObjectGroup(choice) = outcome {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for an object group with no following choice action",
                ));
            }
            self.pending_object_group = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedVenture(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "venture suspended with no following choice action",
                ));
            }
            self.pending_venture = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedProliferate(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for proliferate with no following choice action",
                ));
            }
            self.pending_proliferate = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedComponent(choice) = outcome {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::Runner(_))
            ) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for a component with no following choice action",
                ));
            }
            self.pending_component = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedDiscardPlacement(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for discard placement with no following choice action",
                ));
            }
            self.pending_discard_placement = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedValueChoice(choice) = outcome {
            self.pending_value = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedModes(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for modes with no following choice action",
                ));
            }
            self.pending_modes = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedObjectChoice(choice) = outcome {
            if !matches!(
                next,
                Some(
                    proto::action::Kind::Choose(_)
                        | proto::action::Kind::CancelDecision(_)
                        | proto::action::Kind::ChoosePayment(_)
                )
            ) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for an object choice with no following choice action",
                ));
            }
            self.pending_object_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::Suspended(choice) = outcome {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for targets with no following choice action",
                ));
            }
            self.pending_target_choice = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedTapState(choice) = outcome {
            if !matches!(
                next,
                Some(proto::action::Kind::Choose(_) | proto::action::Kind::CancelDecision(_))
            ) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for a tap-state choice with no following choice action",
                ));
            }
            self.pending_tap_state = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedBasicLandType(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for a basic-land-type choice with no following choice action",
                ));
            }
            self.pending_basic_land_type = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedTextWord(choice) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "priority pass suspended for a text-word choice with no following choice action",
                ));
            }
            self.pending_text_word = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if let MagicOutcome::SuspendedManaAbility(choice) = outcome {
            return self.await_mana_ability(choice, next);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && let Some(choice) = engine.pending_value_decision()
        {
            self.pending_value = Some(choice);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && let Some(payment) = engine.pending_payment()
        {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        if matches!(outcome, MagicOutcome::Committed(_))
            && self.suspend_for_committed_choice(engine, next)?
        {
            return Ok(ActionStatus::Suspended);
        }
        outcome_status(&outcome)
    }

    fn take_special_action(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
    ) -> Result<ActionStatus, ComplianceError> {
        let view = crate::fixture_projection::rules_view(engine, actor);
        let mut effects = view
            .actions
            .iter()
            .filter(|offer| offer.kind == VisibleActionKind::TakeSpecialAction)
            .filter_map(|offer| offer.effect);
        let Some(effect) = effects.next() else {
            return Ok(ActionStatus::Rejected(
                "no special action is available".to_owned(),
            ));
        };
        if effects.next().is_some() {
            return Err(ComplianceError::invalid(
                "special action is ambiguous in this fixture",
            ));
        }
        let outcome = self.submit_new(engine, actor, MagicCommand::TakeSpecialAction { effect })?;
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            self.pending_payment = Some(payment);
            return Ok(ActionStatus::Suspended);
        }
        outcome_status(&outcome)
    }

    fn choose(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::GeneralChoiceAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if engine.pending_trigger_order_decision().is_some() {
            return self.choose_trigger_order(engine, actor, action, next);
        }
        if self.pending_variables.is_some() {
            return self.choose_integer(engine, actor, action, next);
        }
        if self.pending_replacement.is_some() {
            return self.choose_replacement(engine, actor, action, next);
        }
        if self.pending_damage_order.is_some() {
            return self.choose_damage_order(engine, actor, action, next);
        }
        if self.pending_modes.is_some() {
            return self.choose_mode(engine, actor, action, next);
        }
        if self.pending_object_group.is_some() {
            return self.choose_object_group(engine, actor, action, next);
        }
        if self.pending_venture.is_some() {
            return self.choose_venture(engine, actor, action, next);
        }
        if self.pending_proliferate.is_some() {
            return self.choose_proliferate(engine, actor, action, next);
        }
        if self.pending_component.is_some() {
            return self.choose_component(engine, actor, action, next);
        }
        if self.pending_discard_placement.is_some() {
            return self.choose_discard_placement(engine, actor, action, next);
        }
        if self.pending_tap_state.is_some() {
            return self.choose_tap_state(engine, actor, action);
        }
        if self.pending_basic_land_type.is_some() {
            return self.choose_basic_land_type(engine, actor, action, next);
        }
        if self.pending_text_word.is_some() {
            return self.choose_text_word(engine, actor, action);
        }
        if self.pending_mana_ability.is_some() {
            return self.choose_mana_ability(engine, actor, action, next);
        }
        if self.pending_value.is_some() {
            return self.choose_card_name(engine, actor, action);
        }
        if self.pending_target_choice.is_some() {
            return self.choose_target(engine, actor, action, next);
        }
        if self.pending_payment.is_some() {
            return self.choose_payment_sacrifices(engine, actor, action);
        }
        self.choose_object(engine, actor, action, next)
    }

    fn cancel_decision(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if self.pending_variables.is_some() {
            return self.cancel_variable_choice(engine, actor);
        }
        if self.pending_object_group.is_some() {
            return self.cancel_object_group(engine, actor, next);
        }
        if self.pending_venture.is_some()
            || self.pending_proliferate.is_some()
            || self.pending_component.is_some()
            || self.pending_discard_placement.is_some()
        {
            return Ok(ActionStatus::Rejected(
                "proliferate, component, and discard-placement choices are mandatory".to_owned(),
            ));
        }
        if self.pending_basic_land_type.is_some() || self.pending_text_word.is_some() {
            return Ok(ActionStatus::Rejected(
                "word choice is mandatory".to_owned(),
            ));
        }
        if self.pending_value.is_some() {
            return Ok(ActionStatus::Rejected(
                "card-name choice is mandatory".to_owned(),
            ));
        }
        if self.pending_target_choice.is_some() {
            return self.cancel_target_choice(engine, actor);
        }
        if let Some(pending) = self.pending_tap_state.take() {
            if pending.authority != actor {
                self.pending_tap_state = Some(pending);
                return Ok(ActionStatus::Rejected(
                    "cancel actor is not the decision authority".to_owned(),
                ));
            }
            let command_id = engine.pending_command_id().ok_or_else(|| {
                ComplianceError::fault("tap-state choice lost its suspended command")
            })?;
            return outcome_status(&self.submit(
                engine,
                Self::decision_meta(engine, actor, pending.player, command_id),
                pending.cancel(),
            )?);
        }
        self.cancel_object_choice(engine, actor, next)
    }

    fn activate(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::ActivateAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        let tokens_before = (!action.hold && action.created_alias.is_some())
            .then(|| created::token_lineages(engine));
        let source = self.object(engine, &action.source)?;
        let kind = action
            .ability
            .as_ref()
            .and_then(|ability| ability.kind.as_ref());
        let ordinal = match kind {
            Some(proto::ability_reference::Kind::Printed(printed))
                if printed.face.is_none() && printed.ordinal > 0 =>
            {
                printed.ordinal - 1
            }
            Some(proto::ability_reference::Kind::Printed(_)) => {
                return Err(ComplianceError::invalid(
                    "printed ability requires a positive default-face ordinal",
                ));
            }
            Some(proto::ability_reference::Kind::Granted(granted)) => {
                if granted.effect.is_empty() || granted.slot == 0 {
                    return Err(ComplianceError::invalid(
                        "granted ability requires a source alias and a positive slot",
                    ));
                }
                let grantor = self.object(engine, &granted.effect)?;
                let Some(ordinal) =
                    engine.effective_granted_activation_ordinal(source, grantor, granted.slot)
                else {
                    return Ok(ActionStatus::Rejected("unknown_ability".to_owned()));
                };
                ordinal
            }
            Some(
                proto::ability_reference::Kind::Intrinsic(_)
                | proto::ability_reference::Kind::LocalAlias(_),
            )
            | None => {
                return Err(ComplianceError::unsupported(
                    "the Vizier adapter requires a printed or granted ability reference",
                ));
            }
        };
        if let Some(status) = self.activate_mana(engine, actor, source, ordinal, action, next)? {
            return Ok(status);
        }
        let command_id = self.take_command_id();
        let mut outcome = self.submit(
            engine,
            Self::meta(engine, actor, command_id),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                },
            },
        )?;
        if let MagicOutcome::SuspendedModes(decision) = outcome {
            let modes = chosen_modes(action.choices.as_ref())?;
            let Some(command) = decision.choose_modes(modes) else {
                return Ok(ActionStatus::Rejected(
                    "chosen mode is not legal for this ability".to_owned(),
                ));
            };
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        if let MagicOutcome::SuspendedVariables(decision) = outcome {
            let value = chosen_x(action.choices.as_ref())?;
            let Some(command) = decision.choose_x(CheckedI64::new(value)) else {
                return Ok(ActionStatus::Rejected(
                    "chosen X is not payable for this ability".to_owned(),
                ));
            };
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        if let MagicOutcome::Suspended(decision) = outcome {
            if decision.authority != actor {
                if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                    return Err(ComplianceError::invalid(
                        "activation suspended for another target chooser with no following choice action",
                    ));
                }
                self.pending_target_choice = Some(decision);
                self.settle_after_target_choice = !action.hold;
                return Ok(ActionStatus::Suspended);
            }
            let command = self.target_command(engine, &decision, action.choices.as_ref())?;
            outcome = self.submit(engine, Self::meta(engine, actor, command_id), command)?;
        }
        if let MagicOutcome::Suspended(decision) = outcome {
            if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                return Err(ComplianceError::invalid(
                    "activation suspended for another target chooser with no following choice action",
                ));
            }
            self.pending_target_choice = Some(decision);
            self.settle_after_target_choice = !action.hold;
            return Ok(ActionStatus::Suspended);
        }
        outcome = match self
            .resolve_activation_choices(engine, actor, action, next, command_id, outcome)?
        {
            activation_choices::ActivationChoiceProgress::Outcome(outcome) => outcome,
            activation_choices::ActivationChoiceProgress::Status(status) => return Ok(status),
        };
        match outcome_status(&outcome)? {
            ActionStatus::Committed if !action.hold => {
                if engine.pending_target_decision().is_some() {
                    return self.defer_pending_trigger_target(engine, next);
                }
                self.settle_stack(engine)?;
                if self.pending_object_choice.is_some() {
                    if !matches!(
                        next,
                        Some(
                            proto::action::Kind::Choose(_)
                                | proto::action::Kind::CancelDecision(_)
                                | proto::action::Kind::ChoosePayment(_)
                                | proto::action::Kind::Concede(_)
                        )
                    ) {
                        return Err(ComplianceError::invalid(
                            "activation suspended for an object choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_tap_state.is_some() {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "activation suspended for a tap-state choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_basic_land_type.is_some() || self.pending_text_word.is_some() {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "activation suspended for a word choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_modes.is_some() {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "activation settlement suspended for a mode choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_value.is_some() {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "activation settlement suspended for a card-name choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_replacement.is_some()
                    || self.pending_object_group.is_some()
                    || self.pending_venture.is_some()
                    || self.pending_proliferate.is_some()
                    || self.pending_component.is_some()
                    || self.pending_discard_placement.is_some()
                {
                    if !matches!(next, Some(proto::action::Kind::Choose(_))) {
                        return Err(ComplianceError::invalid(
                            "cast settlement suspended for a rules choice with no following choice action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_variables.is_some() {
                    if !matches!(
                        next,
                        Some(
                            proto::action::Kind::ChooseVariables(_)
                                | proto::action::Kind::Choose(_)
                                | proto::action::Kind::Runner(_)
                        )
                    ) {
                        return Err(ComplianceError::invalid(
                            "activation suspended for a variable choice with no following variable action",
                        ));
                    }
                    return Ok(ActionStatus::Suspended);
                }
                if self.pending_payment.is_some() {
                    return Ok(ActionStatus::Suspended);
                }
                self.settle_open_combat(engine)?;
                if let Some(alias) = action.created_alias.as_deref()
                    && let Some(before) = tokens_before.as_deref()
                {
                    created::register(&mut self.lineages, engine, alias, before)?;
                }
                Ok(ActionStatus::Committed)
            }
            status => {
                if action.hold
                    && matches!(status, ActionStatus::Committed)
                    && let Some(alias) = action.created_alias.as_deref()
                {
                    created::register_stack_ability(&mut self.lineages, engine, alias, source)?;
                }
                Ok(status)
            }
        }
    }

    fn attack(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        attack: &proto::AttackAction,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        self.advance_to_attack_declaration(engine)?;
        if !matches!(self.combat_choice_status(engine), ActionStatus::Committed) {
            return Ok(ActionStatus::Suspended);
        }
        let attackers = attack
            .attackers
            .iter()
            .map(|alias| self.object(engine, alias))
            .collect::<Result<Vec<_>, _>>()?;
        let (defender, attacker_defenders) = self.attack_defender_choices(
            engine,
            &attack.attackers,
            attack.defender.as_ref(),
            &attack.attacker_defenders,
        )?;
        let status = self.one(
            engine,
            actor,
            MagicCommand::DeclareAttackers {
                attacker_defenders,
                attackers,
                defender,
                bands: Vec::new(),
            },
        )?;
        let status = self.pay_declaration(engine, status, next)?;
        if matches!(status, ActionStatus::Rejected(_)) && self.capture_pending_rule_choice(engine) {
            return Ok(ActionStatus::Suspended);
        }
        if !matches!(status, ActionStatus::Committed) {
            return Ok(status);
        }
        self.finish_unblocked_combat(engine, actor, defender)?;
        Ok(self.combat_choice_status(engine))
    }
    fn settle_declared_combat(
        &mut self,
        engine: &mut MagicEngine,
        defender: PlayerId,
        status: ActionStatus,
        next: Option<&proto::action::Kind>,
    ) -> Result<ActionStatus, ComplianceError> {
        if !matches!(status, ActionStatus::Committed) {
            return Ok(status);
        }
        if next.is_some_and(|kind| {
            attack_defenders::uses_post_block_priority(kind)
                || matches!(kind, proto::action::Kind::Choose(_))
        }) {
            if let Some(choice) = engine.pending_target_decision() {
                self.pending_target_choice = Some(choice);
                return Ok(ActionStatus::Suspended);
            }
            return Ok(ActionStatus::Committed);
        }
        let attacker = crate::fixture_projection::rules_view(engine, defender)
            .turn
            .active_player
            .ok_or_else(|| ComplianceError::fault("declared combat has no active player"))?;
        self.finish_unblocked_combat(engine, attacker, defender)?;
        self.retain_combat_settlement_target_choice(engine, next)?;
        Ok(ActionStatus::Committed)
    }
    fn settle_open_combat(&mut self, engine: &mut MagicEngine) -> Result<(), ComplianceError> {
        let view = crate::fixture_projection::rules_view(engine, engine.players()[0]);
        let Some(combat) = view.combat.as_ref() else {
            return Ok(());
        };
        let attacker = view
            .turn
            .active_player
            .ok_or_else(|| ComplianceError::fault("combat has no active player"))?;
        let defender = combat
            .defenders
            .first()
            .copied()
            .ok_or_else(|| ComplianceError::fault("combat has no defending player"))?;
        self.finish_unblocked_combat(engine, attacker, defender)
    }
    fn declare_attackers(
        &self,
        engine: &MagicEngine,
        action: &proto::DeclareAttackersAction,
    ) -> Result<MagicCommand, ComplianceError> {
        let (defender, attacker_defenders) = self.attack_defender_choices(
            engine,
            &action.attackers,
            action.defender.as_ref(),
            &action.attacker_defenders,
        )?;
        let attackers = action
            .attackers
            .iter()
            .map(|alias| self.object(engine, alias))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(MagicCommand::DeclareAttackers {
            attacker_defenders,
            attackers,
            defender,
            bands: action
                .bands
                .iter()
                .map(|band| {
                    Ok(vizier_magic::AttackBand {
                        attackers: band
                            .attackers
                            .iter()
                            .map(|alias| self.object(engine, alias))
                            .collect::<Result<_, _>>()?,
                    })
                })
                .collect::<Result<_, ComplianceError>>()?,
        })
    }
    fn declare_blockers(
        &self,
        engine: &MagicEngine,
        action: &proto::DeclareBlockersAction,
    ) -> Result<MagicCommand, ComplianceError> {
        let blocks = action
            .blocks
            .iter()
            .map(|block| {
                Ok(BlockAssignment {
                    blocker: self.object(engine, &block.blocker)?,
                    attacker: self.object(engine, &block.attacker)?,
                })
            })
            .collect::<Result<Vec<_>, ComplianceError>>()?;
        Ok(MagicCommand::DeclareBlockers { blocks })
    }
    fn assign_combat_damage(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        action: &proto::AssignCombatDamageAction,
    ) -> Result<ActionStatus, ComplianceError> {
        let view = crate::fixture_projection::rules_view(engine, actor);
        let defender = view
            .combat
            .as_ref()
            .and_then(|combat| combat.defenders.first())
            .copied()
            .ok_or_else(|| ComplianceError::invalid("combat has no defending player"))?;
        let assignments = action
            .assignments
            .iter()
            .map(|assignment| self.combat_damage_choice(engine, assignment))
            .collect::<Result<Vec<_>, _>>()?;
        let status = self.one(
            engine,
            actor,
            MagicCommand::AssignCombatDamage { assignments },
        )?;
        if matches!(status, ActionStatus::Committed) {
            self.finish_unblocked_combat(engine, actor, defender)?;
        }
        Ok(status)
    }
    fn combat_damage_choice(
        &self,
        engine: &MagicEngine,
        assignment: &proto::DamageAssignment,
    ) -> Result<CombatDamageChoice, ComplianceError> {
        let recipient = match assignment
            .recipient
            .as_ref()
            .and_then(|target| target.kind.as_ref())
        {
            Some(proto::target_ref::Kind::Player(player)) => self
                .players
                .get(player)
                .copied()
                .map(CombatDamageTarget::Player)
                .ok_or_else(|| ComplianceError::invalid(format!("unknown player {player}")))?,
            Some(proto::target_ref::Kind::Object(object)) => {
                CombatDamageTarget::Object(self.object(engine, object)?)
            }
            _ => {
                return Err(ComplianceError::unsupported(
                    "combat damage recipient must be a player or object",
                ));
            }
        };
        Ok(CombatDamageChoice {
            source: self.object(engine, &assignment.source)?,
            recipient,
            amount: assignment.amount,
        })
    }
    fn runner(
        engine: &mut MagicEngine,
        directive: proto::RunnerDirective,
    ) -> Result<ActionStatus, ComplianceError> {
        match directive.kind {
            Some(proto::runner_directive::Kind::Checkpoint(true)) => {
                *engine = vizier_magic_wire::decode_checkpoint_bytes(
                    &vizier_magic_wire::encode_checkpoint_bytes(engine),
                    engine.card_pack().clone(),
                )
                .map_err(|error| ComplianceError::fault(format!("checkpoint: {error}")))?;
                Ok(ActionStatus::Committed)
            }
            Some(proto::runner_directive::Kind::AssertReplay(true)) => {
                let record = engine.serialization_record();
                let replayed =
                    MagicEngine::production_replay(record.initial_state, engine.batches())
                        .map_err(|error| ComplianceError::fault(format!("replay: {error}")))?;
                if replayed != *engine.state() {
                    return Err(ComplianceError::fault("assert_replay state mismatch"));
                }
                Ok(ActionStatus::Committed)
            }
            _ => Err(ComplianceError::invalid("runner directive has no kind")),
        }
    }
    fn one(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command: MagicCommand,
    ) -> Result<ActionStatus, ComplianceError> {
        let outcome = self.submit_new(engine, actor, command)?;
        self.primitive_outcome(outcome)
    }
    fn object(&self, engine: &MagicEngine, alias: &str) -> Result<ObjectId, ComplianceError> {
        if let Some(id) = crate::observe::live_aliases(engine, &self.lineages).get(alias) {
            return Ok(*id);
        }
        let lineage = self
            .lineages
            .get(alias)
            .ok_or_else(|| ComplianceError::invalid(format!("unknown object alias {alias}")))?;
        engine
            .state()
            .objects()
            .iter()
            .find_map(|(id, object)| (object.provenance.lineage == *lineage).then_some(id))
            .ok_or_else(|| ComplianceError::invalid(format!("object {alias} is not live")))
    }
    fn target(
        &self,
        engine: &MagicEngine,
        target: &proto::TargetRef,
    ) -> Result<Target, ComplianceError> {
        match target.kind.as_ref() {
            Some(proto::target_ref::Kind::Player(player)) => self
                .players
                .get(player)
                .copied()
                .map(Target::Player)
                .ok_or_else(|| ComplianceError::invalid(format!("unknown player {player}"))),
            Some(proto::target_ref::Kind::Object(alias)) => {
                self.object(engine, alias).map(Target::Object)
            }
            Some(proto::target_ref::Kind::Team(_) | proto::target_ref::Kind::LastKnown(_)) => {
                Err(ComplianceError::unsupported(
                    "team and last-known targets are not in the initial adapter slice",
                ))
            }
            None => Err(ComplianceError::invalid("target has no kind")),
        }
    }
    fn target_command(
        &self,
        engine: &MagicEngine,
        decision: &vizier_magic::PendingTargetDecision,
        choices: Option<&proto::ChoiceSet>,
    ) -> Result<MagicCommand, ComplianceError> {
        let groups = choices.map_or(&[][..], |choices| choices.target_groups.as_slice());
        if groups.is_empty() {
            return Err(ComplianceError::invalid(
                "targeted action requires explicit target-group choices",
            ));
        }
        let groups = groups
            .iter()
            .map(|group| {
                Ok(vizier_magic::TargetSelection {
                    group_id: group.occurrence,
                    targets: group
                        .targets
                        .iter()
                        .map(|target| self.target(engine, target))
                        .collect::<Result<Vec<_>, _>>()?,
                    divisions: group.divisions.clone(),
                })
            })
            .collect::<Result<Vec<_>, ComplianceError>>()?;
        Ok(MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups,
        })
    }
}
#[cfg(test)]
#[path = "execute_tests.rs"]
mod tests;
include!("execute_first_target.rs");
