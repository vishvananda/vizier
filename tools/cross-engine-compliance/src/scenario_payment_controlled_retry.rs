//! Match Cantrip's automatic retry after a repeated, already failed payment.

use std::sync::Arc;

use cantrip_script::parse::{ActionStep, ScriptStep, ScriptVerb};
use vizier_compliance::ComplianceError;
use vizier_core::{PlayerId, StateRevision};
use vizier_magic::{
    MagicCommand, MagicOutcome, ManaPaymentChoice, PlayerView, SemanticObjectReferences,
    SemanticPendingSubject, SimulationPaymentSelection, VisibleManaPaymentDecision,
};

use super::{
    ManaSource, Result, Scenario, check_refused_variable, named_mana_source, scripted_sources,
};

#[derive(Clone)]
pub(crate) struct FailedControlledPayment {
    answers: ControlledPaymentAnswers,
    recipient: Arc<PlayerView>,
}

#[derive(Clone, PartialEq, Eq)]
struct ControlledPaymentAnswers {
    revision: StateRevision,
    payer: PlayerId,
    authority: PlayerId,
    subject: SemanticPendingSubject,
    announcement: SemanticObjectReferences,
    selection: SimulationPaymentSelection,
}

impl FailedControlledPayment {
    pub(super) fn capture(
        recipient: &PlayerView,
        payment: &VisibleManaPaymentDecision,
        sources: &[ManaSource],
    ) -> Option<Self> {
        Some(Self {
            answers: ControlledPaymentAnswers::capture(recipient, payment, sources)?,
            recipient: Arc::new(recipient.clone()),
        })
    }
}

impl ControlledPaymentAnswers {
    fn capture(
        recipient: &PlayerView,
        payment: &VisibleManaPaymentDecision,
        sources: &[ManaSource],
    ) -> Option<Self> {
        let pending = recipient.recipient().graph().pending_payment.as_ref()?;
        if payment.subject == payment.authority
            || !payment.cancelable
            || !matches!(
                pending.subject,
                SemanticPendingSubject::Cast(_)
                    | SemanticPendingSubject::CastBack(_)
                    | SemanticPendingSubject::CastFace { .. }
            )
        {
            return None;
        }
        Some(Self {
            revision: recipient.view().revision,
            payer: payment.subject,
            authority: payment.authority,
            subject: pending.subject,
            announcement: pending.announcement.clone(),
            selection: scripted_sources(sources),
        })
    }
}

pub(super) fn repeated(
    previous: &FailedControlledPayment,
    recipient: &PlayerView,
    payment: &VisibleManaPaymentDecision,
    sources: &[ManaSource],
    next: Option<&ScriptStep>,
) -> bool {
    matches!(next, Some(ScriptStep::Action(step))
        if step.verb == ScriptVerb::PayCost && step.bot as u32 == payment.subject.0
            && step.named("X").is_some())
        && ControlledPaymentAnswers::capture(recipient, payment, sources).as_ref()
            == Some(&previous.answers)
}

/// Cantrip can repeat a doomed X before eliminating the last few failed
/// questions. Vizier has already proved the chosen X has no completion.
/// Elide only a prefix of the mana answers witnessed on that exact failed
/// attempt, and actually submit the X to the current recipient decision.
pub(crate) fn try_reversed_x_prefix(
    scenario: &mut Scenario,
    actor: PlayerId,
    step: &ActionStep,
    next: &[ScriptStep],
) -> Result<Option<usize>> {
    let Some(failed) = scenario.failed_controlled_payment.as_ref() else {
        return Ok(None);
    };
    let answers = &failed.answers;
    let Some(x) = step.named("X").and_then(|x| x.parse::<u32>().ok()) else {
        return Ok(None);
    };
    if step.verb != ScriptVerb::PayCost
        || step.refused
        || step.bot as u32 != answers.payer.0
        || actor != answers.authority
        || !answers.announcement.target_groups.is_empty()
        || answers.announcement.choices.as_ref().is_none_or(|choices| {
            choices.variables.as_slice()
                != [(vizier_magic::state::VariableId(0), i64::from(x).into())]
                || !choices.modes.is_empty()
        })
    {
        return Ok(None);
    }
    let current = scenario
        .clients
        .read(&scenario.engine, actor, |recipient| {
            recipient.view().revision == answers.revision
                && recipient.view().variable.as_ref().is_some_and(|variable| {
                    variable.subject == answers.payer
                        && variable.authority == answers.authority
                        && variable
                            .variables
                            .iter()
                            .all(|domain| !domain.contains(i64::from(x).into()))
                })
                && recipient
                    .recipient()
                    .graph()
                    .pending_variables
                    .as_ref()
                    .is_some_and(|pending| pending.subject == answers.subject)
        })?;
    if !current {
        return Ok(None);
    }
    let Some(payment) = failed.recipient.view().payment.as_ref() else {
        return Ok(None);
    };
    let mut picked = Vec::new();
    let pack = scenario.engine.card_pack();
    for followup in next {
        let ScriptStep::Action(followup) = followup else {
            return Ok(None);
        };
        if followup.bot as u32 != answers.payer.0 {
            return Ok(None);
        }
        if followup.verb == ScriptVerb::PayCost && followup.named("X").is_some() {
            check_refused_variable(scenario, step)?;
            return Ok(Some(picked.len()));
        }
        if followup.verb != ScriptVerb::Activate
            || followup.refused
            || followup.arguments.iter().any(|argument| {
                !matches!(
                    argument.key.as_deref(),
                    Some("Color" | "Ability" | "X" | "Sacrifice")
                )
            })
        {
            return Ok(None);
        }
        let Some(source) = named_mana_source(&failed.recipient, pack, payment, followup, &picked)
        else {
            return Ok(None);
        };
        picked.push(source);
        let selection = scripted_sources(&picked);
        if !answers.selection.sources.starts_with(&selection.sources)
            || !answers
                .selection
                .special_sources
                .starts_with(&selection.special_sources)
        {
            return Ok(None);
        }
    }
    Ok(None)
}

pub(super) fn restart(
    scenario: &mut Scenario,
    actor: PlayerId,
    payment: &VisibleManaPaymentDecision,
) -> Result<MagicOutcome> {
    let outcome = scenario.clients.answer(
        &mut scenario.engine,
        actor,
        payment.subject,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.revision,
            choice: ManaPaymentChoice::Cancel,
        },
    )?;
    if matches!(outcome, MagicOutcome::SuspendedVariables(_)) {
        Ok(outcome)
    } else {
        Err(ComplianceError::fault(
            "the failed announcement did not restart at X",
        ))
    }
}
