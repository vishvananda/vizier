//! What a payer can do at a payment prompt: pay the whole cost at once, as
//! chosen or as auto-pay plans it, pay life where the cost allows it, or
//! decline. A payment is never made in parts.

use std::collections::BTreeMap;
use vizier_core::ObjectId;

use super::ManaAbilityActivation;
use crate::state::EffectId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManaPaymentChoice {
    /// Choose one other player, before any mana abilities are activated.
    Assist {
        player: vizier_core::PlayerId,
    },
    /// The assistant chooses an exact amount of the locked generic cost.
    Contribute {
        amount: i64,
        payment: PaymentSelection,
    },
    /// The whole payment as the payer chose it, validated and committed
    /// together; a refused payment changes nothing.
    Pay(PaymentSelection),
    /// The whole payment as the engine plans it -- floating mana first, the
    /// least flexible first, then the sources that pay the rest --
    /// sacrificing `sacrifices` for the cost's additional costs.
    AutoPay {
        sacrifices: Vec<ObjectId>,
    },
    /// Select the optional kicker cost before paying; spends no resources.
    Kick,
    /// The same for the second kicker cost that the card prints.
    KickSecond,
    /// Elect one more payment of this repeatable additional-cost instance.
    /// The historical API name serves replicate and squad; typed metadata owns its cost.
    Replicate {
        ability: vizier_content_magic::AbilityDefId,
    },
    /// Elect bargain before paying the spell's additional sacrifice cost.
    Bargain,
    /// Elect the optional total-power teamwork tap cost.
    Teamwork,
    /// Select the optional buyback cost before paying; spends no resources.
    Buyback,
    /// Reveal a card in hand and add its text and splice cost to this announcement.
    Splice {
        source: ObjectId,
        ability_ordinal: u32,
    },
    PayLife,
    Cancel,
}

impl ManaPaymentChoice {
    /// Auto-pay for a cost that sacrifices nothing.
    #[must_use]
    pub const fn auto_pay() -> Self {
        Self::AutoPay {
            sacrifices: Vec::new(),
        }
    }
}

/// One floating pick in a payment explicitly allocated to a locked component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FloatingManaAssignment {
    /// Position in the payment's ordered floating picks, not the mana pool.
    pub pick: u32,
    pub requirement: crate::state::CostComponentId,
}

/// Everything a payment spends, as the payer chose it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaymentSelection {
    /// Exact life paid for Phyrexian symbols, using only the named mana for the rest.
    pub phyrexian_life: u32,
    /// The mana abilities to activate, in order: what one makes can pay the
    /// costs of those after it.
    pub sources: Vec<ManaAbilityActivation>,
    /// Source-specific optional mana rewards, chosen as those sources resolve.
    pub triggered_mana: PaymentTriggeredMana,
    /// Special mana sources, such as mana paid for with life.
    pub special_sources: Vec<EffectId>,
    /// The floating mana to spend, one mana each: an index into the payer's
    /// pool, repeated for each mana taken from that unit.
    pub floating: Vec<u32>,
    /// Selected floating picks that must pay particular cost components.
    pub floating_assignments: Vec<FloatingManaAssignment>,
    /// The objects sacrificed for the cost's additional costs.
    pub sacrifices: Vec<ObjectId>,
    /// The counters named for a cost that takes counters of any kind. The
    /// payment also takes the ones that leave the payer no choice.
    pub counters: Vec<crate::state::CounterPick>,
}

/// An entry with no rewards explicitly declines that source's optional mana.
pub type PaymentTriggeredMana = BTreeMap<ObjectId, Vec<super::TriggeredManaSelection>>;

/// Why a client's payment offers name no payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentOfferError {
    /// An offer the prompt did not make.
    UnknownOffer,
    /// An offer whose object this viewer cannot name.
    UnknownSource,
}

impl super::VisibleManaPaymentDecision {
    /// Bind the single current replicate instance named by a public election.
    #[must_use]
    pub fn replicate_election(
        &self,
        mut offers: impl Iterator<Item = u64>,
    ) -> Option<vizier_content_magic::AbilityDefId> {
        let id =
            vizier_content_magic::AbilityDefId::from_index(u32::try_from(offers.next()?).ok()?);
        (offers.next().is_none() && self.replicate_available.contains(&id)).then_some(id)
    }

    /// The payment `offers` name, in their order. Offers share one
    /// namespace: each is a source, a floating mana or a sacrifice this
    /// prompt made. `resolve` maps a viewer handle to its object.
    ///
    /// # Errors
    /// An offer the prompt did not make, or whose object has no handle.
    pub fn selection(
        &self,
        offers: impl IntoIterator<Item = u64>,
        resolve: impl Fn(u64) -> Option<ObjectId>,
    ) -> Result<PaymentSelection, PaymentOfferError> {
        let mut selection = PaymentSelection::default();
        for id in offers {
            if let Some(offer) = self.floating.iter().find(|offer| offer.id == id) {
                selection.floating.push(offer.unit);
            } else if let Some(offer) = self.sacrifices.iter().find(|offer| offer.id == id) {
                let object = resolve(offer.object).ok_or(PaymentOfferError::UnknownSource)?;
                match offer.counter {
                    Some(kind) => selection
                        .counters
                        .push(crate::state::CounterPick { object, kind }),
                    None => selection.sacrifices.push(object),
                }
            } else {
                let offer = self
                    .sources
                    .iter()
                    .find(|offer| offer.id == id)
                    .ok_or(PaymentOfferError::UnknownOffer)?;
                match offer.special_source {
                    Some(effect) => selection.special_sources.push(effect),
                    None => selection.sources.push(ManaAbilityActivation {
                        source: offer
                            .source
                            .and_then(&resolve)
                            .ok_or(PaymentOfferError::UnknownSource)?,
                        ability_ordinal: offer.ability_ordinal,
                        mana_kind: offer.mana_kind,
                        sacrifice: offer
                            .sacrifice
                            .map(|object| resolve(object).ok_or(PaymentOfferError::UnknownSource))
                            .transpose()?,
                        counters_removed: None,
                    }),
                }
            }
        }
        Ok(selection)
    }
}
