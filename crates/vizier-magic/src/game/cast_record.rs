//! The casting facts of one spell, and the one test that reads them.
//!
//! A resolving spell reads its own record. A permanent's entry trigger reads
//! the record observed on the predecessor spell (CR 400.7d). An object that
//! was not a spell has no record, so every positive fact is false for it.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    ArrivalZone, CastCostKind, CastFact, CastOrigin, CastOriginOwner, CastTest,
};
use vizier_core::PlayerId;
use vizier_rules::CastZone;

use super::evaluator::{CastOriginRead, StackTargets};
use super::query::RulesQuery;
use crate::state::{
    CastMethod, ObjectLocation, ObjectReference, ObjectRole, RegionScope, RuleTag, SpectacleCost,
    SpellState, StackChoices, TargetRef, ZoneKind,
};

#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent casting election"
)]
pub(in crate::game) struct CastRecord {
    caster: PlayerId,
    from: ObjectLocation,
    via: CastMethod,
    bargained: bool,
    surged: bool,
    sneak: bool,
    spectacle: bool,
    emerged: bool,
    /// The X of an optional additional cost, which is how often it was paid.
    additional: bool,
}

impl CastRecord {
    pub(in crate::game) fn from_role(role: &ObjectRole) -> Option<Self> {
        let ObjectRole::Spell(spell) = role else {
            return None;
        };
        Some(Self::from_spell(spell))
    }

    fn from_spell(spell: &SpellState) -> Self {
        Self {
            caster: spell.controller,
            from: spell.cast_from,
            via: spell.cast_via,
            bargained: spell.choices.bargained.is_paid(),
            surged: spell.choices.surged.is_paid(),
            sneak: spell.choices.sneak.is_some(),
            spectacle: spell.choices.spectacle == SpectacleCost::Paid,
            emerged: spell.choices.emerged.is_paid(),
            additional: spell
                .choices
                .variables
                .get(&crate::state::VariableId(0))
                .is_some_and(|times| times.get() > 0),
        }
    }

    /// A copy of a spell was not cast (CR 707.10).
    fn was_cast(self) -> bool {
        self.via != CastMethod::Copy
    }

    fn via_rule(self, rule: RuleTag) -> bool {
        self.via == CastMethod::Alternative(rule)
    }
}

/// The zone that a spell of `caster` was cast from, as a predicate reads it.
/// The work is constant.
pub(in crate::game) fn origin_read(
    query: RulesQuery<'_>,
    from: ObjectLocation,
    caster: PlayerId,
) -> Option<CastOriginRead> {
    let region = query.active_game().regions.get(from.region)?;
    let zone = match region.kind {
        ZoneKind::Hand => CastZone::Hand,
        ZoneKind::Graveyard => CastZone::Graveyard,
        ZoneKind::Exile => CastZone::Exile,
        ZoneKind::Library => CastZone::Library,
        // No atom names these zones: only an atom for any zone holds.
        ZoneKind::Battlefield | ZoneKind::Stack | ZoneKind::Command | ZoneKind::Ante => {
            CastZone::Any
        }
    };
    let owner = if let RegionScope::Player(owner) = region.scope {
        Some(owner)
    } else {
        None
    };
    Some(CastOriginRead {
        zone,
        owner,
        caster,
    })
}

/// The cast record of a spell on the stack, as a predicate reads it. `None`
/// is an object that is not a spell; `Some(None)` is a copy.
#[expect(
    clippy::option_option,
    reason = "no spell differs from a copy, which was not cast"
)]
pub(in crate::game) fn spell_origin(
    query: RulesQuery<'_>,
    role: &ObjectRole,
) -> Option<Option<CastOriginRead>> {
    let ObjectRole::Spell(spell) = role else {
        return None;
    };
    if spell.cast_via == CastMethod::Copy {
        return Some(None);
    }
    origin_read(query, spell.cast_from, spell.controller).map(Some)
}

/// The permanents and players that the chosen targets name. A target that
/// left the battlefield is no permanent (rule 115.1). The work is bounded by
/// the number of targets.
pub(in crate::game) fn stack_targets(
    query: RulesQuery<'_>,
    choices: &StackChoices,
) -> StackTargets {
    let mut targets = StackTargets::default();
    for target in choices.targets() {
        match target {
            TargetRef::Object(object) => {
                if query
                    .object(*object)
                    .is_some_and(|state| matches!(state.role, ObjectRole::Permanent(_)))
                {
                    targets.permanents.push(ObjectReference::Live(*object));
                }
            }
            TargetRef::Player(player) => targets.players.push(*player),
            TargetRef::Team(_) => {}
        }
    }
    targets
}

/// Test one fact for an ability controlled by `controller`. `entry` is the
/// place that the permanent entered the battlefield from, which only an
/// entry observation knows. The work is constant: it reads one record and at
/// most two regions.
pub(in crate::game) fn holds(
    query: RulesQuery<'_>,
    record: Option<CastRecord>,
    entry: Option<ObjectLocation>,
    controller: PlayerId,
    test: CastTest,
) -> bool {
    if let CastFact::Arrived {
        zone,
        own,
        by_controller,
    } = test.fact
    {
        let kind = match zone {
            ArrivalZone::Graveyard => ZoneKind::Graveyard,
            ArrivalZone::Library => ZoneKind::Library,
        };
        let from_it = |place: ObjectLocation| {
            if own {
                place == query.location(kind, Some(controller))
            } else {
                query
                    .active_game()
                    .regions
                    .get(place.region)
                    .is_some_and(|region| region.kind == kind)
            }
        };
        // A spell that resolves enters from the stack, so only its cast
        // record names the zone that the card left (rule 601.2a).
        let cast_from_it = record.is_some_and(|record| {
            record.was_cast()
                && (!by_controller || record.caster == controller)
                && from_it(record.from)
        });
        return (cast_from_it || entry.is_some_and(from_it)) != test.negated;
    }
    let fact = record.is_some_and(|record| match test.fact {
        CastFact::Cast {
            origin,
            by_controller,
        } => {
            record.was_cast()
                && (!by_controller || record.caster == controller)
                && origin_holds(query, record, controller, origin)
        }
        // A copy keeps the costs chosen for the original (CR 707.10).
        CastFact::CostPaid(CastCostKind::Surge) => record.surged,
        CastFact::CostPaid(CastCostKind::Sneak) => record.sneak,
        CastFact::CostPaid(CastCostKind::Spectacle) => record.spectacle,
        CastFact::CostPaid(CastCostKind::Emerge) => record.emerged,
        CastFact::CostPaid(CastCostKind::Madness) => record.via_rule(super::madness::MADNESS_CAST),
        CastFact::CostPaid(CastCostKind::Mayhem) => record.via_rule(super::mayhem::MAYHEM_CAST),
        CastFact::CostPaid(CastCostKind::Additional) => record.additional,
        CastFact::Bargained => record.bargained,
        CastFact::Foretold => record.via_rule(super::foretell::FORETELL_CAST),
        CastFact::Arrived { .. } => false,
    });
    fact != test.negated
}

fn origin_holds(
    query: RulesQuery<'_>,
    record: CastRecord,
    controller: PlayerId,
    origin: CastOrigin,
) -> bool {
    let (zone, owner) = match origin {
        CastOrigin::Anywhere => return true,
        CastOrigin::Hand(owner) => (ZoneKind::Hand, owner),
        CastOrigin::Graveyard(owner) => (ZoneKind::Graveyard, owner),
        CastOrigin::Exile => return record.from == query.location(ZoneKind::Exile, None),
    };
    match owner {
        CastOriginOwner::Any => query
            .active_game()
            .regions
            .get(record.from.region)
            .is_some_and(|region| region.kind == zone),
        CastOriginOwner::Controller => record.from == query.location(zone, Some(controller)),
        CastOriginOwner::Caster => record.from == query.location(zone, Some(record.caster)),
    }
}
