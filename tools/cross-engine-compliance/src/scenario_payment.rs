//! Complete an ordinary payment from the script's visible mana activations.
use cantrip_script::parse::{ActionStep, ScriptStep, ScriptVerb, ZoneKind};
use vizier_compliance::ComplianceError;
use vizier_core::{DecisionId, PlayerId, StateRevision};
use vizier_magic::{
    AnalysisHandle, MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentOutcomeScope,
    PaymentPlanningLimits, PaymentSelection, RecipientPaymentFactsSource, SemanticEffectHandle,
    SemanticPendingSubject, SimulationActionKind, SimulationError, SimulationManaActivation,
    SimulationPaymentSelection, VariableSelection, VisibleMana, VisibleManaPaymentDecision,
    VisibleTarget, plan_recipient_payment_with_mana_choices, prepare_recipient_payment_prefix,
    prepare_recipient_payment_prefix_with_counters, quote_ordered_resolution_mana_payment,
    quote_recipient_phyrexian_payment, quote_recipient_resolution_mana_payment,
    quote_restricted_mana_conversions,
    state::{GameInt, ManaKind},
    supports_ordered_resolution_mana_payment,
};

use super::{Result, Scenario, card_handles, choices, mana_kind, pick};

#[path = "scenario_payment_controlled_mana.rs"]
mod controlled_mana;
pub(super) use controlled_mana::controlled_mana_refusal;
#[path = "scenario_payment_controlled_retry.rs"]
mod controlled_retry;
pub(super) use controlled_retry::{FailedControlledPayment, try_reversed_x_prefix};

pub(super) fn has_complete_quote(
    recipient: &vizier_magic::PlayerView,
    pack: &vizier_magic::CardPack,
) -> Result<bool> {
    let report = vizier_magic::plan_recipient_payment_with_picks(
        pack,
        &recipient
            .recipient()
            .search_request(&RecipientPaymentFactsSource, &[], 1, [0; 32]),
        recipient.view(),
        &[],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..Default::default()
        },
    )
    .map_err(|error| {
        ComplianceError::unsupported(format!("payment quote unavailable: {error:?}"))
    })?;
    if report.plan.is_none() && report.truncated {
        return Err(ComplianceError::unsupported(
            "payment quote exhausted its search",
        ));
    }
    Ok(report.plan.is_some())
}

fn observes_resolution_payment(steps: &[ScriptStep], payer: PlayerId) -> bool {
    let [
        ScriptStep::Refused { action, .. },
        ScriptStep::Action(answer),
        ..,
    ] = steps
    else {
        return false;
    };
    action.bot as u32 == payer.0
        && answer.bot == action.bot
        && action.arguments.is_empty()
        && !action.text.contains('(')
        && matches!(action.verb, ScriptVerb::Target | ScriptVerb::Choose)
        && matches!(
            answer.verb,
            ScriptVerb::Accept | ScriptVerb::Decline | ScriptVerb::PayCost
        )
}

#[path = "scenario_payment_triggered_mana.rs"]
mod triggered_mana;

#[path = "scenario_payment_cast.rs"]
mod cast;
use cast::{
    announced_election, conspire_offer, declared_mana, paid_cast_cost, pending_cast_lineage,
    spend_announced_mana, spent_kinds,
};
pub(super) use cast::{
    conspire_refusal, inline_election_count, supports, supports_inline, try_announced_election,
    try_flash_after_target, try_teamwork_after_target,
};

#[path = "scenario_payment_activations.rs"]
mod activations;
pub(super) use activations::{
    PriorityManaChoice, check_refused_variable, choose_priority_mana_variant,
    optional_source_counter_payment, try_alternative_life, try_repeated_destruction_cost,
    try_variable_resolution_cost,
};
use activations::{destruction_payment, mana_output_bundle, pay_destruction_costs, repeated_count};

#[path = "scenario_payment_elections.rs"]
mod elections;
pub(super) use elections::{
    finish, ordered_cost_available, squad_exile_refusal, try_assist, try_explicit,
};
use elections::{inline_election, spend_floating};

#[path = "scenario_payment_settlement.rs"]
mod settlement;
pub(super) use settlement::finish_for;

#[path = "scenario_payment_quotes.rs"]
mod quotes;
use quotes::{
    AnnouncedCostBranch, announced_cost_branch, announced_cost_objects, commit_resolution_mana,
    implicitly_closes_mana_window, is_announcement, named_mana_source, plan_assist,
    plan_assist_window, quote_announcement_cost, resumes_announcement_payment, staged_cost_objects,
    staged_resolution_payment, verify_cost_object_refusal,
};
pub(super) use quotes::{
    bare_announcement_cost_available, bare_resolution_cost_available, cost_object_refusal,
    decline_unpayable_waterbend, try_assist_contribution,
};

#[path = "scenario_payment_sources.rs"]
mod sources;
use sources::{
    counter_payments, dependent_source_plan, exact_plan, is_payment_tap, life_subject,
    mana_source_ability_matches, mana_subject, payment_source_produces, quote_draft,
    quote_scripted_payment, quote_scripted_payment_with_elections,
    quote_scripted_payment_with_mana_choices, resolution_mana_variants, resolution_variant_step,
    sacrifice_offers, scripted_sources, tap_observer, tap_options,
};
pub(super) use sources::{
    cumulative_mana_actions, draft_life, draft_mana, draft_tapped, draft_undo_available,
    forced_mana_offers, has_sacrifice_count, try_forced_mana, try_resolution_mana,
    try_resolution_mana_variant, try_sacrifice, try_sacrifice_names, undo_payment_draft,
};

#[derive(Debug, Clone, Copy)]
struct DeclaredMana {
    kind: ManaKind,
    as_kind: Option<ManaKind>,
    restriction: Option<&'static str>,
}

pub(super) struct LifeElection {
    payer: PlayerId,
    authority: PlayerId,
    id: DecisionId,
    revision: StateRevision,
    life: u32,
}

impl LifeElection {
    fn matches(&self, payment: &VisibleManaPaymentDecision) -> bool {
        self.payer == payment.subject
            && self.authority == payment.authority
            && self.id == payment.id
            && self.revision == payment.revision
    }
}

// Cantrip declines each alternative in order. The native cursor stays at the
// combined payment until the script pays one alternative or declines the last.
#[derive(Clone, Copy)]
pub(super) struct OrderedPayment {
    subject: SemanticPendingSubject,
    payer: PlayerId,
    alternative: usize,
}

pub(super) fn is_resolution(subject: Option<SemanticPendingSubject>) -> bool {
    matches!(
        subject,
        Some(
            SemanticPendingSubject::ResolutionSpell(_)
                | SemanticPendingSubject::ResolutionAbility(_)
                | SemanticPendingSubject::RetainedResolutionAbility(_)
        )
    )
}

struct AssistReplay {
    caster: PlayerId,
    caster_start: usize,
    answer: usize,
    selection: SimulationPaymentSelection,
}

#[derive(Clone)]
struct ManaSource {
    id: u64,
    activation: Activation,
}

#[derive(Clone)]
enum Activation {
    Permanent(SimulationManaActivation),
    Effect(SemanticEffectHandle),
}

impl ManaSource {
    fn ordinary(
        source: u64,
        ordinal: u32,
        mana: Option<vizier_magic::state::ManaPick>,
        id: u64,
    ) -> Self {
        Self {
            id,
            activation: Activation::Permanent(SimulationManaActivation {
                source: AnalysisHandle(source),
                ordinal,
                mana,
                sacrifice: None,
                counters_removed: None,
            }),
        }
    }

    fn permanent(&self) -> Option<u64> {
        match &self.activation {
            Activation::Permanent(activation) => Some(activation.source.0),
            Activation::Effect(_) => None,
        }
    }
}

// A Cantrip checkpoint can inspect a partly funded announcement. These
// sources stay in the client until the same fenced payment is submitted.
pub(super) struct Draft {
    id: DecisionId,
    revision: StateRevision,
    authority: PlayerId,
    payer: PlayerId,
    sources: Vec<ManaSource>,
    mana: VisibleMana,
    life: Option<i64>,
    tapped: Vec<(AnalysisHandle, bool)>,
}

impl Draft {
    fn belongs_to(&self, payment: &VisibleManaPaymentDecision) -> bool {
        self.id == payment.id
            && self.revision == payment.revision
            && self.authority == payment.authority
    }
}

enum Plan {
    FinishAssistWindow(SimulationPaymentSelection),
    Contribute(AssistReplay),
    Repeat {
        spell: AnalysisHandle,
        times: usize,
        first: SimulationPaymentSelection,
    },
    Floating,
    Stage(Draft),
    ActivateResolutionMana(SimulationManaActivation),
    Decline,
    AbortUnpayableLife,
    RetryControlled,
    Scripted(SimulationPaymentSelection),
}
