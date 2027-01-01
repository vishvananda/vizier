//! What spending each source of a payment gives up. The automatic payment of
//! the host and the plans of a recipient both rank their sources here.
//!
//! Every fact is one that the payer sees: the types and mana abilities of its
//! sources, the choices that it made for the spell and the order of the zones.
//! A recipient rebuilds the battlefield, its hand and its graveyard in the
//! order of its view, so equal sources tie in the same order on both sides.
//! Object identities are not that order.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use vizier_core::{ObjectId, PlayerId};

use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{ManaKind, ZoneKind};

/// Where a source lies: the battlefield, the payer's hand, its graveyard or
/// elsewhere, and its place in that zone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    zone: u8,
    index: usize,
}

/// One source with one of its abilities. The payer spends the lowest first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SourceRank {
    /// The source leaves its zone.
    pub(super) irreversible: u32,
    /// A choice for the spell reads the source.
    pub(super) protected: u32,
    pub(super) creatures: u32,
    /// The source has an ability, not a mana ability, that needs its tap
    /// symbol and that the other sources can still pay for. Its mana would
    /// shut that ability off.
    pub(super) tap_uses: u32,
    /// The colors that the source can make. A generic cost takes the source
    /// with the fewest, so a later colored cost keeps its sources.
    pub(super) colors: u32,
    /// A permanent that is not a land and makes a color.
    pub(super) nonlands: u32,
    /// The ways to activate the source that the payment offers.
    pub(super) offers: u32,
    pub(super) place: Place,
}

/// The sources of a whole payment. The two parts stand apart so that a payer
/// can compare what stays payable between them.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct PaymentRank {
    pub(super) kept: KeptRank,
    pub(super) spent: SpentRank,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct KeptRank {
    irreversible: u32,
    protected: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SpentRank {
    creatures: u32,
    tap_uses: u32,
    colors: u32,
    nonlands: u32,
    offers: u32,
    places: Vec<Place>,
}

impl PaymentRank {
    /// The sum over `sources`, with one entry for each source of the payment.
    pub(super) fn of(sources: impl Iterator<Item = SourceRank>) -> Self {
        let mut total = Self::default();
        for source in sources {
            let Self { kept, spent } = &mut total;
            kept.irreversible = kept.irreversible.saturating_add(source.irreversible);
            kept.protected = kept.protected.saturating_add(source.protected);
            spent.creatures = spent.creatures.saturating_add(source.creatures);
            spent.tap_uses = spent.tap_uses.saturating_add(source.tap_uses);
            spent.colors = spent.colors.saturating_add(source.colors);
            spent.nonlands = spent.nonlands.saturating_add(source.nonlands);
            spent.offers = spent.offers.saturating_add(source.offers);
            spent.places.push(source.place);
        }
        total.spent.places.sort_unstable();
        total
    }
}

/// The ranks of the sources of one payment. It reads each source once.
pub(super) struct SourceRanks {
    player: PlayerId,
    protected: Vec<ObjectId>,
    places: OnceCell<BTreeMap<ObjectId, Place>>,
    sources: RefCell<BTreeMap<ObjectId, SourceRank>>,
}

impl SourceRanks {
    pub(super) fn new(player: PlayerId, protected: &[ObjectId]) -> Self {
        Self {
            player,
            protected: protected.to_vec(),
            places: OnceCell::new(),
            sources: RefCell::default(),
        }
    }

    /// Whether a choice for the spell reads `source`.
    pub(super) fn protects(&self, source: ObjectId) -> bool {
        self.protected.contains(&source)
    }

    pub(super) fn place(&self, engine: &MagicEngine, source: ObjectId) -> Place {
        let elsewhere = Place { zone: 3, index: 0 };
        let places = self.places.get_or_init(|| {
            let zones = [
                engine.location(ZoneKind::Battlefield, None),
                engine.location(ZoneKind::Hand, Some(self.player)),
                engine.location(ZoneKind::Graveyard, Some(self.player)),
            ];
            (0..)
                .zip(zones)
                .flat_map(|(zone, location)| {
                    let objects = engine.objects_in(location).iter().enumerate();
                    objects.map(move |(index, object)| (*object, Place { zone, index }))
                })
                .collect()
        });
        places.get(&source).copied().unwrap_or(elsewhere)
    }

    /// The rank of `activation` in a payment that offers `offers`.
    pub(super) fn source(
        &self,
        engine: &MagicEngine,
        offers: &[ManaAbilityActivation],
        activation: ManaAbilityActivation,
    ) -> SourceRank {
        let leaves = super::payment::delve::is_delve(activation)
            || engine
                .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
                .and_then(|ability| ability.activation.as_ref())
                .is_some_and(|ability| ability.source_disposition.leaves_battlefield());
        let known = self.sources.borrow().get(&activation.source).copied();
        let source = known.unwrap_or_else(|| {
            let read = self.read(engine, offers, activation.source);
            self.sources.borrow_mut().insert(activation.source, read);
            read
        });
        SourceRank {
            irreversible: u32::from(leaves),
            ..source
        }
    }

    /// The rank of the sources of `plan`, each with the first of its abilities
    /// that the plan uses.
    pub(super) fn plan(
        &self,
        engine: &MagicEngine,
        offers: &[ManaAbilityActivation],
        plan: &[ManaAbilityActivation],
    ) -> PaymentRank {
        let mut seen = BTreeSet::new();
        PaymentRank::of(
            plan.iter()
                .filter(|activation| seen.insert(activation.source))
                .map(|activation| self.source(engine, offers, *activation)),
        )
    }

    /// What every ability of a source shares.
    fn read(
        &self,
        engine: &MagicEngine,
        offers: &[ManaAbilityActivation],
        source: ObjectId,
    ) -> SourceRank {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_payment_preference_characteristic_lookups(2);
        let land = engine
            .object_has_permanent_type(source, vizier_content_magic::PermanentType::Land)
            .unwrap_or(false);
        let mut count = 0_u32;
        let mut colors = BTreeSet::new();
        for offer in offers.iter().filter(|offer| offer.source == source) {
            count = count.saturating_add(1);
            let units = engine
                .mana_units_for(self.player, *offer)
                .unwrap_or_default();
            colors.extend(
                units
                    .iter()
                    .map(|unit| unit.kind)
                    .filter(|kind| *kind != ManaKind::Colorless),
            );
        }
        SourceRank {
            irreversible: 0,
            protected: u32::from(self.protects(source)),
            creatures: u32::from(engine.is_current_creature(source)),
            tap_uses: u32::from(has_tap_use(engine, offers, source)),
            colors: u32::try_from(colors.len()).unwrap_or(u32::MAX),
            nonlands: u32::from(!land && !colors.is_empty()),
            offers: count,
            place: self.place(engine, source),
        }
    }
}

/// Whether `source` has an ability on the battlefield, not a mana ability,
/// that taps it and that stays payable: one other source pays for the present
/// payment at least, and the rest must cover the mana value of the ability.
/// An ability that nothing can pay for loses nothing when its source taps.
fn has_tap_use(engine: &MagicEngine, offers: &[ManaAbilityActivation], source: ObjectId) -> bool {
    let others = offers
        .iter()
        .map(|offer| offer.source)
        .filter(|other| *other != source)
        .collect::<BTreeSet<_>>()
        .len();
    let payable = |cost: Option<vizier_content_magic::CostExprId>| {
        let value = cost
            .and_then(|cost| engine.pack.catalog().cost_mana_value(cost, 0))
            .unwrap_or(0);
        usize::try_from(value).is_ok_and(|value| value < others)
    };
    engine
        .effective_activated_abilities(source)
        .into_iter()
        .flatten()
        .any(|(_, ability)| {
            ability
                .active_zones
                .zones
                .contains(&vizier_content_magic::AbilityZone::Battlefield)
                && ability.activation.as_ref().is_some_and(|cost| {
                    !cost.is_mana_ability
                        && cost.source_symbol_tap_state() == Some(true)
                        && payable(cost.mana_cost)
                })
        })
}
