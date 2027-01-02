//! Standing keyword costs for spells a player casts (rules 118.9, 601.2b,
//! 611.3, 702.76 and 702.173). A live grant supplies a price and a predicate.
//! The turn record supplies eligibility independently of the granting source.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, FaceDefId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{SpellAbility, SpellChange};

use super::MagicEngine;
use super::in_flight::InFlightSubject;
use super::offered_cost::Offer;
use super::{cost_spell_filter, freerunning, prowl_history, standing_spells};
use crate::state::{FreerunningCost, ProwlCost, StackChoices};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Price {
    Prowl([u8; 7]),
    Freerunning([u8; 7]),
}

impl Price {
    pub(super) fn elect(self, choices: &mut StackChoices) {
        match self {
            Self::Prowl(_) => choices.prowl = ProwlCost::Paid,
            Self::Freerunning(_) => choices.freerunning = FreerunningCost::Paid,
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Prowl(_) => "Pay prowl cost",
            Self::Freerunning(_) => "Pay freerunning cost",
        }
    }

    fn mana(self) -> [u8; 7] {
        match self {
            Self::Prowl(mana) | Self::Freerunning(mana) => mana,
        }
    }
}

fn price(rule: &StaticRestriction) -> Option<Price> {
    let StaticRestriction::SpellRule { changes, .. } = rule else {
        return None;
    };
    let [SpellChange::GrantAbility(ability)] = changes.as_slice() else {
        return None;
    };
    match ability {
        SpellAbility::Prowl(mana) => Some(Price::Prowl(*mana)),
        SpellAbility::Freerunning(mana) => Some(Price::Freerunning(*mana)),
        SpellAbility::Convoke
        | SpellAbility::Improvise
        | SpellAbility::Undaunted
        | SpellAbility::Affinity(_)
        | SpellAbility::Cascade
        | SpellAbility::Storm
        | SpellAbility::Delve
        | SpellAbility::Replicate
        | SpellAbility::Emerge
        | SpellAbility::Demonstrate
        | SpellAbility::Ripple
        | SpellAbility::Rebound
        | SpellAbility::Casualty(_) => None,
    }
}

pub(super) fn stated(pack: &crate::CardPack, id: AbilityDefId) -> Option<Price> {
    if !pack.runtime_index.grants_prowl && !pack.runtime_index.grants_freerunning {
        return None;
    }
    let ability = pack.catalog().ability(id)?;
    ability
        .programs
        .continuous
        .iter()
        .filter_map(|program| pack.static_restriction(*program))
        .find_map(price)
}

/// Inspect the effective face and binding of each live rule. For a mana
/// restriction the spell has the ability even before the damage requirement
/// has been met. The election additionally checks the caster's turn record.
fn matching(
    engine: &MagicEngine,
    player: PlayerId,
    object: ObjectId,
    face: Option<FaceDefId>,
    election: bool,
) -> Vec<(Offer, Price)> {
    let mut offers = Vec::new();
    let index = &engine.pack.runtime_index;
    if !index.grants_prowl && !index.grants_freerunning {
        return offers;
    }
    if election
        && !engine.player(player).is_some_and(|state| {
            state.designations.iter().any(|d| {
                (index.grants_prowl && d.kind == prowl_history::ENTITLEMENT)
                    || (index.grants_freerunning && d.kind == freerunning::ENTITLEMENT)
            })
        })
    {
        return offers;
    }
    let query = engine.rules_query();
    let Ok(live) = engine.live_static_restrictions() else {
        return offers;
    };
    if live.is_empty() {
        return offers;
    }
    let Ok(current) = query.current_characteristics_shared(object) else {
        return offers;
    };
    let Some(spell) = cost_spell_filter::announced(
        query,
        object,
        face,
        &current,
        &std::collections::BTreeMap::default(),
    ) else {
        return offers;
    };
    for rule in live.iter() {
        let Some(price) = price(&rule.restriction) else {
            continue;
        };
        let StaticRestriction::SpellRule { rule: standing, .. } = &rule.restriction else {
            continue;
        };
        if !super::prohibition::binds(query, rule, standing.players, player)
            || !standing_spells::describes(query, rule, player, Some(object), &spell, None, false)
        {
            continue;
        }
        let eligible = !election
            || match price {
                Price::Freerunning(_) => freerunning::entitled(engine, player),
                Price::Prowl(_) => prowl_history::eligible_types(engine, player, spell.type_line()),
            };
        if eligible && let Ok(ability) = standing_spells::granting_ability(query, rule) {
            offers.push((
                Offer {
                    source: rule.source,
                    ability,
                },
                price,
            ));
        }
    }
    offers
}

pub(super) fn has_freerunning(
    engine: &MagicEngine,
    object: ObjectId,
    face: Option<FaceDefId>,
) -> bool {
    if !engine.pack.runtime_index.grants_freerunning {
        return false;
    }
    let caster = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject.object_opt() == Some(object))
        .map(|cursor| cursor.meta.player)
        .or_else(|| engine.priority_holder());
    caster.is_some_and(|player| {
        matching(engine, player, object, face, false)
            .iter()
            .any(|(_, cost)| matches!(cost, Price::Freerunning(_)))
    })
}

pub(super) fn offers(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Vec<Offer> {
    let object = subject.object();
    let face = cost_spell_filter::chosen_face(engine, subject, object);
    let mut offers = matching(engine, player, object, face, true);
    offers.sort_unstable_by_key(|(offer, _)| offer.ability);
    offers.dedup_by_key(|(offer, _)| offer.ability);
    offers.into_iter().map(|(offer, _)| offer).collect()
}

/// The offered ability id keeps a granted price distinct from a printed
/// instance of the same keyword. Never infer a paid keyword from history.
pub(super) fn payment(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
    face: Option<FaceDefId>,
) -> Option<[u8; 7]> {
    let ability = choices.offered?;
    let object = subject.object();
    let back = matches!(subject, InFlightSubject::CastBack(_));
    if !super::collect_evidence_cast::alternative_allowed(engine, object, player, back)
        || choices.variables.values().any(|value| value.get() != 0)
        || crate::state::validate_stack_choices(choices).is_err()
    {
        return None;
    }
    let face = face.or_else(|| cost_spell_filter::chosen_face(engine, subject, object));
    matching(engine, player, object, face, true)
        .into_iter()
        .find(|(offer, _)| offer.ability == ability)
        .map(|(_, cost)| cost.mana())
}
