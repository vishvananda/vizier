//! Bind sources that become available only while paying an announced cost.

use super::super::{
    MagicEngine, ManaAbilityActivation, PaymentOfferError, PaymentSelection,
    VisibleManaPaymentDecision,
};
use super::sources::{CountedPlanProbe, needs_count};
use crate::{AnalysisHandle, SemanticSelectedManaSource};
use vizier_core::ObjectId;

pub(in crate::game) fn prospective_counted_sources(
    engine: &MagicEngine,
) -> impl Iterator<Item = ManaAbilityActivation> {
    engine
        .pending_payment()
        .into_iter()
        .flat_map(|pending| pending.sources)
        .filter(move |source| is_prospective_counted_source(engine, *source))
}

pub(in crate::game) fn is_prospective_counted_source(
    engine: &MagicEngine,
    source: ManaAbilityActivation,
) -> bool {
    source.sacrifice.is_none() && source.counters_removed.is_none() && needs_count(engine, source)
}

impl MagicEngine {
    /// Whether a source has the typed counted activation shape used by a
    /// prospective payment command. The draft still requires a prefix proof.
    pub fn can_prepare_prospective_mana_source(&self, source: ManaAbilityActivation) -> bool {
        is_prospective_counted_source(self, source)
    }

    /// Merge root-bound prospective sources into one payment as ordinary picks.
    ///
    /// A descriptor carries a visible source and its typed activation. Only
    /// the current command's staged prefix can authorize it.
    ///
    /// # Errors
    /// Rejects stale decisions, unbound sources, issued offers represented as
    /// prospective picks, invalid positions and illegal source orders.
    pub fn bind_prospective_mana_sources(
        &self,
        payment: &VisibleManaPaymentDecision,
        selection: &mut PaymentSelection,
        prospective: &[(u32, SemanticSelectedManaSource)],
        resolve: impl Fn(AnalysisHandle) -> Option<ObjectId>,
    ) -> Result<(), PaymentOfferError> {
        if prospective.is_empty() {
            return Ok(());
        }
        let invalid = PaymentOfferError::UnknownOffer;
        let cursor = self.in_flight.as_ref().ok_or(invalid)?;
        let pending = self.pending_payment().ok_or(invalid)?;
        if pending.id != payment.id
            || pending.expected_revision != payment.revision
            || pending.authority != payment.authority
            || pending.player != payment.subject
        {
            return Err(invalid);
        }
        let total = selection.sources.len().saturating_add(prospective.len());
        if total > 128 || !prospective.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return Err(invalid);
        }
        let mut issued = selection.sources.iter();
        let mut prospective = prospective.iter().peekable();
        let mut sources = Vec::with_capacity(total);
        for index in 0..u32::try_from(total).map_err(|_| invalid)? {
            let source = if prospective.peek().is_some_and(|(slot, _)| *slot == index) {
                let (_, draft) = prospective.next().ok_or(invalid)?;
                if index == 0
                    || payment.sources.iter().any(|offer| {
                        offer.source == Some(draft.source.0)
                            && offer.ability_ordinal == draft.ability_ordinal
                            && offer.mana_kind == draft.mana_kind
                            && offer.sacrifice.is_none()
                    })
                {
                    return Err(invalid);
                }
                if draft.sacrifice.is_some() || draft.counters_removed.is_some() {
                    return Err(invalid);
                }
                let source = ManaAbilityActivation {
                    source: resolve(draft.source).ok_or(PaymentOfferError::UnknownSource)?,
                    ability_ordinal: draft.ability_ordinal,
                    mana_kind: draft.mana_kind,
                    sacrifice: None,
                    counters_removed: None,
                };
                if !is_prospective_counted_source(self, source) {
                    return Err(invalid);
                }
                source
            } else {
                *issued.next().ok_or(invalid)?
            };
            sources.push(source);
        }
        if issued.next().is_some() || prospective.next().is_some() {
            return Err(invalid);
        }
        let available = self.payment_mana_candidates(pending.player, cursor.subject, true);
        let mut probe =
            CountedPlanProbe::for_offers(self, pending.player, cursor.subject, &available)
                .ok_or(invalid)?;
        if !probe.admits_with_rewards(&sources, &selection.triggered_mana) {
            return Err(invalid);
        }
        selection.sources = sources;
        Ok(())
    }
}
