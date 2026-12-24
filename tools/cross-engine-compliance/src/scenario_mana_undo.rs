//! The scenario host can take back an authorized mana transaction in the same window.
use vizier_compliance::ComplianceError;
use vizier_core::{PlayerId, StateRevision};
use vizier_magic::{
    MagicEngine,
    state::{
        MagicEventKind, ObjectRole, PriorityState, RulesSource, VisibilityScope, ZoneMoveReason,
    },
};

use super::{Result, Scenario, choices, payment};

#[derive(Default)]
pub(super) struct Journal {
    open: Option<Candidate>,
    entries: Vec<Entry>,
}

struct Candidate {
    before: MagicEngine,
    payer: PlayerId,
}

struct Entry {
    candidate: Candidate,
    after: StateRevision,
}

/// Anchor to an offered mana ability or special action in the payer's PlayerView.
/// The committed receipt determines whether it produced reversible mana.
pub(super) fn begin(scenario: &mut Scenario, payer: PlayerId) {
    if let Some(journal) = &mut scenario.mana_undo {
        journal.open = Some(Candidate {
            before: scenario.engine.clone(),
            payer,
        });
    }
}

pub(super) fn finish(scenario: &mut Scenario) -> Result<()> {
    let Some(candidate) = scenario
        .mana_undo
        .as_mut()
        .and_then(|journal| journal.open.take())
    else {
        return Ok(());
    };
    let payer = candidate.payer;
    let before = candidate.before.state().revision();
    let after = scenario.engine.state().revision();
    let pending = scenario.read(payer, |view| choices::decision_shape(view).is_some())?;
    let same_window = scenario.read(payer, |view| {
        view.priority.holder == Some(payer) && view.terminal.is_none()
    })?;
    let receipt = scenario
        .engine
        .batches()
        .get(candidate.before.batches().len()..)
        .ok_or_else(|| ComplianceError::fault("mana transaction history moved backwards"))?;
    let journal = scenario.mana_undo.as_mut().expect("open undo journal");
    if before == after && pending {
        journal.open = Some(candidate);
    } else if same_window && !pending && receipt_is_reversible(receipt, payer) {
        if journal
            .entries
            .last()
            .is_some_and(|entry| entry.after != before)
        {
            journal.entries.clear();
        }
        journal.entries.push(Entry { candidate, after });
    }
    Ok(())
}

pub(super) fn available(scenario: &mut Scenario, payer: PlayerId) -> Result<bool> {
    if payment::draft_undo_available(scenario, payer)? {
        return Ok(true);
    }
    let Some(journal) = scenario.mana_undo.as_ref() else {
        return Ok(false);
    };
    if !journal.entries.last().is_some_and(|entry| {
        entry.candidate.payer == payer && entry.after == scenario.engine.state().revision()
    }) {
        return Ok(false);
    }
    scenario.read(payer, |view| {
        view.priority.holder == Some(payer)
            && view.terminal.is_none()
            && choices::decision_shape(view).is_none()
    })
}

pub(super) fn restore(scenario: &mut Scenario, payer: PlayerId) -> Result<()> {
    if payment::undo_payment_draft(scenario, payer)? {
        return Ok(());
    }
    if !available(scenario, payer)? {
        return Err(ComplianceError::unsupported(
            "no reversible priority mana transaction at the scripted Undo",
        ));
    }
    let journal = scenario.mana_undo.as_mut().expect("offered undo journal");
    let entry = journal.entries.pop().expect("offered undo entry");
    scenario.clients = scenario.clients.fork(&entry.candidate.before)?;
    scenario.engine = entry.candidate.before;
    Ok(())
}

/// A pending answer can span several calls, but a turn change, new decision
/// authority, random outcome, disclosure or any unknown event seals the draft.
/// Use the committed event classifications only to check reversibility.
fn receipt_is_reversible(receipt: &[vizier_magic::state::CommittedBatch], payer: PlayerId) -> bool {
    let mut produced_mana = false;
    let mut payer_life_loss = None;
    for event in receipt.iter().flat_map(|batch| &batch.events) {
        match &event.kind {
            MagicEventKind::ManaChanged {
                player,
                before,
                after,
                ..
            } if *player == payer => {
                produced_mana |= after.iter().any(|unit| {
                    before
                        .iter()
                        .all(|prior| prior.produced_by != unit.produced_by)
                });
            }
            MagicEventKind::PermanentChanged { .. }
            | MagicEventKind::ObjectCounterChanged { .. }
            | MagicEventKind::RulesHistoryChanged { .. }
            | MagicEventKind::RulesHistoryAppended { .. }
            | MagicEventKind::TurnUsageChanged { .. } => {}
            MagicEventKind::PriorityChanged {
                before: PriorityState::Window { holder: before, .. },
                after: PriorityState::Window { holder: after, .. },
                ..
            } if before == after => {}
            MagicEventKind::LifeChanged { player, before, after, .. } if *player == payer => {
                if after < before {
                    payer_life_loss = Some(event.sequence);
                }
            }
            // Life loss can grant Spectacle eligibility as part of the same receipt.
            MagicEventKind::PlayerDesignationsChanged { player, before, after, .. }
                if *player == payer
                    && payer_life_loss.is_some_and(|loss| event.provenance.parent == Some(loss))
                    && after.strip_prefix(before.as_slice()).is_some_and(|added| {
                        matches!(added, [designation] if matches!(designation.source, RulesSource::Rule(_)))
                    }) => {}
            MagicEventKind::ObjectInformationCaptured(capture)
                if capture.visibility == VisibilityScope::Public => {}
            MagicEventKind::ZoneChanged(batch)
                if batch.transitions.iter().all(|transition| {
                    transition.reason == ZoneMoveReason::Sacrifice
                        && transition.last_known.visibility == VisibilityScope::Public
                        && !transition
                            .last_known
                            .object
                            .representation
                            .card_like()
                            .is_some_and(|card| card.face.face_down.is_some())
                        && transition
                            .successors
                            .iter()
                            .all(|successor| matches!(successor.object.role, ObjectRole::ZoneCard))
                }) => {}
            _ => return false,
        }
    }
    produced_mana
}
