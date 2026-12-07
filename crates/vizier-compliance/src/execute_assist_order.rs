//! Verify the final journal order of the two Assist mana windows.

use vizier_core::PlayerId;
use vizier_magic::state::MagicEventKind;
use vizier_magic::{MagicEngine, MagicOutcome, ManaAbilityActivation, ManaPaymentChoice};

use crate::ComplianceError;

pub(super) struct Windows {
    assistant: PlayerId,
    caster: PlayerId,
    sources: Vec<(PlayerId, ManaAbilityActivation)>,
}

pub(super) fn before_commit(engine: &MagicEngine, choice: &ManaPaymentChoice) -> Option<Windows> {
    let ManaPaymentChoice::Pay(selection) = choice else {
        return None;
    };
    let cursor = engine.serialization_record().in_flight?;
    let progress = cursor.assist?;
    let contribution = progress.contribution?;
    let caster = cursor
        .activated_mana_abilities
        .into_iter()
        .chain(selection.sources.iter().copied());
    if contribution.payment.sources.is_empty() || caster.clone().next().is_none() {
        return None;
    }
    let sources = contribution
        .payment
        .sources
        .into_iter()
        .map(|source| (progress.assistant, source))
        .chain(caster.map(|source| (progress.caster, source)))
        .collect();
    Some(Windows {
        assistant: progress.assistant,
        caster: progress.caster,
        sources,
    })
}

impl Windows {
    pub(super) fn verify(self, outcome: &MagicOutcome) -> Result<(), ComplianceError> {
        let MagicOutcome::Committed(batch) = outcome else {
            return Err(ComplianceError::fault("Assist mana windows did not commit"));
        };
        let mut first_available = 0;
        for (payer, source) in self.sources {
            let index = batch.events.iter().position(|event| match &event.kind {
                MagicEventKind::PermanentChanged {
                    object,
                    tapped_by: Some(player),
                    ..
                } => *object == source.source && *player == payer,
                MagicEventKind::ZoneChanged(batch) => batch.transitions.iter().any(|change| {
                    change.old_object == source.source
                        || Some(change.old_object) == source.sacrifice
                }),
                _ => false,
            });
            let Some(index) = index.filter(|index| *index >= first_available) else {
                return Err(ComplianceError::fault(
                    "Assist mana sources committed out of window order",
                ));
            };
            first_available = index + 1;
        }
        for payer in [self.assistant, self.caster] {
            let spend = batch.events.iter().position(|event| {
                matches!(event.kind, MagicEventKind::ManaChanged {player, ..} if player == payer)
            });
            if spend.is_none_or(|index| index < first_available) {
                return Err(ComplianceError::fault(
                    "Assist spent mana before both windows completed",
                ));
            }
        }
        Ok(())
    }
}
