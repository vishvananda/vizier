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

use super::EngineFault;
use super::evaluator::{CastOriginRead, StackTargets};
use super::query::RulesQuery;
use crate::state::{
    CAST_ORIGIN_DESIGNATION, CastMethod, DesignationKindId, DesignationOccurrenceId,
    DesignationState, Duration, GameInt, ObjectLocation, ObjectReference, ObjectRole, ObjectState,
    RegionScope, RuleTag, RulesSource, SpectacleCost, SpellState, StackChoices, TargetRef,
    Timestamp, TypedValue, ZoneKind,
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
    /// What the card's "as you cast this spell" condition answered.
    held: bool,
}

impl CastRecord {
    /// The player who cast the spell.
    pub(in crate::game) const fn caster(&self) -> PlayerId {
        self.caster
    }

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
            held: spell.choices.held_as_cast,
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

/// The kind of source that the record of a cast has.
pub(crate) const ORIGIN_RULE: RuleTag = RuleTag(400_705);

/// The zones that the record of a cast names, in the order of their numbers.
const ORIGIN_ZONES: [CastZone; 5] = [
    CastZone::Any,
    CastZone::Hand,
    CastZone::Graveyard,
    CastZone::Exile,
    CastZone::Library,
];

/// Players that the record can name. A seat number is small.
const SEATS: i64 = 1 << 16;

/// The record that a permanent keeps of its cast (rule 400.7d): the zone,
/// the caster and the player whose zone it was, as one number.
fn origin_value(cast: CastOriginRead) -> Option<i64> {
    let zone = ORIGIN_ZONES.iter().position(|zone| *zone == cast.zone)?;
    let caster = i64::from(cast.caster.0);
    let owner = cast.owner.map_or(0, |owner| i64::from(owner.0) + 1);
    (caster < SEATS && owner < SEATS)
        .then(|| i64::try_from(zone).ok())?
        .map(|zone| zone + 1 + 8 * caster + 8 * SEATS * owner)
}

fn origin_of(value: i64) -> Option<CastOriginRead> {
    if value <= 0 {
        return None;
    }
    let zone = *ORIGIN_ZONES.get(usize::try_from(value % 8 - 1).ok()?)?;
    let caster = PlayerId(u32::try_from(value / 8 % SEATS).ok()?);
    let owner = value / (8 * SEATS);
    if owner > SEATS {
        return None;
    }
    let owner = if owner == 0 {
        None
    } else {
        Some(PlayerId(u32::try_from(owner - 1).ok()?))
    };
    Some(CastOriginRead {
        zone,
        owner,
        caster,
    })
}

/// Both the known and opaque forms of a masked creature must state one
/// public cast record. A change of spell controller can make its two players
/// different. The player whose hand was used remains the one who cast it.
pub(super) fn recorded_hand<'a, O: 'a, C: 'a>(
    query: RulesQuery<'_>,
    mut origins: impl Iterator<Item = &'a TypedValue<O, C>>,
    on_stack: bool,
) -> Option<PlayerId> {
    let origin = match origins.next()? {
        TypedValue::Integer(value) => origin_of(value.get())?,
        TypedValue::Bool(_)
        | TypedValue::Player(_)
        | TypedValue::Object(_)
        | TypedValue::Component(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::Color(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::Rule(_) => return None,
    };
    let actor = origin.owner?;
    (origins.next().is_none()
        && origin.zone == CastZone::Hand
        // The stack record was made at cast time. The permanent's
        // second record is made when the spell finishes resolving.
        && (!on_stack || origin.caster == actor)
        && query.player(actor).is_some()
        && query.player(origin.caster).is_some())
    .then_some(actor)
}

/// Whether `value` is a record that this module makes.
pub(crate) fn valid_origin(value: i64) -> bool {
    origin_of(value).is_some()
}

/// The record that the permanent of `spell` enters with. A copy of a spell
/// was not cast (rule 707.10).
pub(super) fn entry(
    query: RulesQuery<'_>,
    spell: &ObjectState,
    created_at: Timestamp,
    designations: &mut Vec<DesignationState>,
) -> Result<(), EngineFault> {
    entry_for_role(query, &spell.role, created_at, designations)
}

/// A face-down cast with automatic reveals needs its original hand on the
/// stack too, so recipient reconstruction can restore the same casting zone.
pub(super) fn entry_for_role(
    query: RulesQuery<'_>,
    role: &ObjectRole,
    created_at: Timestamp,
    designations: &mut Vec<DesignationState>,
) -> Result<(), EngineFault> {
    let Some(value) = spell_origin(query, role).flatten().and_then(origin_value) else {
        return Ok(());
    };
    let id = designations
        .iter()
        .map(|designation| designation.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    designations.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind: CAST_ORIGIN_DESIGNATION,
        slot: 0,
        value: TypedValue::Integer(GameInt::new(value)),
        source: RulesSource::Rule(ORIGIN_RULE),
        created_at,
        duration: Duration::Permanent,
    });
    Ok(())
}

/// The zone of a cast from a hand, as the row of a stack spell states it. The
/// state never holds this kind: a root reads it and keeps the zone in the
/// spell.
pub(in crate::game) const STATED_CAST_ORIGIN: DesignationKindId = DesignationKindId(70_730);

/// The value of that statement, if a root needs it for this object.
pub(in crate::game) fn stated_hand_origin(
    query: RulesQuery<'_>,
    object: &ObjectState,
) -> Option<i64> {
    if !query.pack.records_cast_origins() {
        return None;
    }
    spell_origin(query, &object.role)
        .flatten()
        .filter(|cast| cast.zone == CastZone::Hand)
        .and_then(origin_value)
}

/// How an object was cast, as a predicate reads it: a spell states it, the
/// permanent that it became keeps it (rule 400.7d), and a card in a zone was
/// not cast. `Some(None)` was not cast and `None` has no such fact. The work
/// is linear in the designations of one object.
#[expect(
    clippy::option_option,
    reason = "no record differs from an object without the fact"
)]
pub(in crate::game) fn object_origin(
    query: RulesQuery<'_>,
    object: &ObjectState,
) -> Option<Option<CastOriginRead>> {
    match &object.role {
        ObjectRole::Spell(_) => spell_origin(query, &object.role),
        ObjectRole::ZoneCard => Some(None),
        ObjectRole::Permanent(_) => Some(object.designations.iter().find_map(|designation| {
            if designation.kind == CAST_ORIGIN_DESIGNATION
                && let TypedValue::Integer(value) = designation.value
            {
                origin_of(value.get())
            } else {
                None
            }
        })),
        ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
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
    // This fact needs an exact object reference and cannot be read from a record.
    // Fail closed here for either polarity; the object query owns its evaluation.
    if test.fact == CastFact::SnowManaOfOwnColorSpent {
        return false;
    }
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
        CastFact::HeldAsCast => record.held,
        CastFact::HeldOrPaid => record.held || record.additional,
        // The observer of an entry answers this from the payment.
        CastFact::Arrived { .. } | CastFact::ManaPaid | CastFact::SnowManaOfOwnColorSpent => false,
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
