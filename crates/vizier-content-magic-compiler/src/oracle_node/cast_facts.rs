//! How the source or the event's subject was cast (CR 400.7d, 601.2).
//!
//! One classifier reads the filter. An entry trigger holds the fact as its
//! intervening condition; a resolving spell queries it about itself. Facts
//! with an older dedicated condition or query keep that reading.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    ArrivalZone, CastCostKind, CastFact, CastOrigin, CastOriginOwner, CastTest,
};
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::bindings::{Resolution, Scope};
use super::trigger::NodeTrigger;
use crate::{AbilityZone, TriggerConditionSpec, TriggerEventKind, TriggerSubject};

/// The optional additional cost that a face prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OptionalCost {
    Evidence,
    /// A card of one creature type revealed from hand (rule 701.20a).
    Reveal(&'static str),
    Other,
}

/// The optional additional cost among the abilities of a face.
pub(super) fn optional_cost(abilities: &[ir::Ability]) -> Option<OptionalCost> {
    abilities.iter().find_map(|mut ability| {
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        if let ir::Ability::Casting(ir::CastingRule::ReduceForEachPaid { cost, .. }) = ability
            && super::counted_cost::fixed_evidence(cost)
        {
            return Some(OptionalCost::Evidence);
        }
        let ir::Ability::Casting(ir::CastingRule::AdditionalCost {
            cost,
            optional: true,
            repetition: ir::CostRepetition::Once,
        }) = ability
        else {
            return None;
        };
        Some(
            if matches!(
                cost.parts.as_slice(),
                [ir::CostPart::Keyword {
                    action: ir::CostKeyword::CollectEvidence,
                    ..
                }]
            ) {
                OptionalCost::Evidence
            } else if let Some(subtype) = super::cost::revealed_creature_type(cost) {
                OptionalCost::Reveal(subtype)
            } else {
                OptionalCost::Other
            },
        )
    })
}

/// "If evidence was collected" (CR 701.59c) beside an optional evidence cost.
fn evidence_collected(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::Earlier {
                what: ir::EarlierObjects::Evidence,
                measure: ir::ObjectMeasure::Count,
                result: None,
                filter: None,
                by: None,
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
        }
    )
}

const ADDITIONAL_PAID: CastTest = CastTest {
    fact: CastFact::CostPaid(CastCostKind::Additional),
    negated: false,
};

/// "If this spell was ..." read by the spell, or a copy of it, as it resolves.
pub(super) fn spell_condition(
    scope: &mut Scope,
    condition: &ir::Condition,
    optional: Option<OptionalCost>,
) -> Option<Register> {
    if scope.resolution != Resolution::Spell {
        return None;
    }
    let test = if let ir::Condition::Outcome(ir::PriorOutcome::MayhemPaid) = condition {
        CastTest {
            fact: CastFact::CostPaid(CastCostKind::Mayhem),
            negated: false,
        }
    } else if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    {
        let test = cast_test(filter, optional)?;
        // A resolving spell has not entered the battlefield.
        if matches!(test.fact, CastFact::Arrived { .. }) {
            return None;
        }
        test
    } else if optional == Some(OptionalCost::Evidence) && evidence_collected(condition) {
        ADDITIONAL_PAID
    } else {
        return None;
    };
    let code = scope.emitter.constant(i64::from(test.code()));
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SpellCastTest,
        inputs: vec![code],
    });
    Some(out)
}

/// The intervening condition of an entry trigger about the entering object.
/// The observation of the entry holds the predecessor spell's facts, so both
/// checks of the "if" agree (CR 603.4).
/// Whether the condition says how an object was cast.
pub(super) fn names_cast(condition: &ir::Condition) -> bool {
    matches!(
        super::flow::polarity(condition).0,
        ir::Condition::ObjectMatches {
            filter: ir::ObjectFilter::Cast { .. },
            ..
        }
    )
}

/// "If one or more of them entered from a graveyard or was cast from a
/// graveyard" on a grouped entry: the observer tests each member (rule 603.4),
/// so the group holds the members that came from there.
pub(super) fn group_entry_condition(condition: &ir::Condition, trigger: &mut NodeTrigger) -> bool {
    let spec = &trigger.spec;
    if spec.event != TriggerEventKind::ZoneChange
        || spec.subject != TriggerSubject::SimultaneousMatching
        || spec.from_zone.is_some()
        || spec.to_zone != Some(AbilityZone::Battlefield)
        || spec.intervening_condition.is_some()
        || !spec.additional_events.is_empty()
        || !trigger.alternatives.is_empty()
    {
        return false;
    }
    let arrived = any_member(condition)
        .and_then(|filter| cast_test(filter, None))
        .filter(|test| matches!(test.fact, CastFact::Arrived { .. }) && !test.negated);
    let unpaid = none_paid(condition).then_some(CastTest {
        fact: CastFact::ManaPaid,
        negated: true,
    });
    let Some(test) = arrived.or(unpaid) else {
        return false;
    };
    trigger.spec.intervening_condition = Some(TriggerConditionSpec::CastFact(test));
    true
}

pub(super) fn entry_condition(
    condition: &ir::Condition,
    trigger: &mut NodeTrigger,
    optional: Option<OptionalCost>,
) -> bool {
    let spec = &trigger.spec;
    if spec.event != TriggerEventKind::ZoneChange
        || spec.from_zone.is_some()
        || spec.to_zone != Some(AbilityZone::Battlefield)
        || !spec.additional_events.is_empty()
        || !trigger.alternatives.is_empty()
    {
        return false;
    }
    let (condition, inverted) = super::flow::polarity(condition);
    if optional == Some(OptionalCost::Evidence) && evidence_collected(condition) {
        if spec.subject != TriggerSubject::Source {
            return false;
        }
        let mut test = ADDITIONAL_PAID;
        test.negated = inverted;
        trigger.spec.intervening_condition = Some(TriggerConditionSpec::CastFact(test));
        return true;
    }
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return false;
    };
    let source = matches!(object, ir::ObjectRef::Source) && spec.subject == TriggerSubject::Source;
    let entering_subject = matches!(object, ir::ObjectRef::EventSubject)
        && matches!(
            spec.subject,
            TriggerSubject::Any
                | TriggerSubject::SourceOrMatching
                | TriggerSubject::EnteredTappedPermanent
        );
    if !source && !entering_subject {
        return false;
    }
    let Some(mut test) = cast_test(filter, optional) else {
        return false;
    };
    test.negated ^= inverted;
    // "You cast it", "it was bargained" and the spectacle payment of the
    // source already have their own conditions.
    if source
        && !test.negated
        && matches!(
            test.fact,
            CastFact::Cast {
                origin: CastOrigin::Anywhere,
                by_controller: true,
            } | CastFact::Bargained
                | CastFact::CostPaid(CastCostKind::Spectacle)
        )
    {
        return false;
    }
    trigger.spec.intervening_condition = Some(TriggerConditionSpec::CastFact(test));
    true
}

/// "If one or more of them ...": the description of a member, when one member
/// that matches it makes the condition true.
fn any_member(condition: &ir::Condition) -> Option<&ir::ObjectFilter> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let ir::ObjectSet::Matching { objects, filter } = objects.as_ref() else {
        return None;
    };
    matches!(objects.as_ref(), ir::ObjectSet::EventGroup).then_some(filter)
}

/// "If none of them were cast or no mana was spent to cast them". A spell
/// that resolves puts its one permanent onto the battlefield, so a member for
/// which mana was spent is alone in its event, and the members that were not
/// paid for are all of them or none. A member that was not cast had no mana
/// spent for it, so the second half of the text holds when the first one does.
fn none_paid(condition: &ir::Condition) -> bool {
    fn none(condition: &ir::Condition, member: fn(&ir::ObjectFilter) -> bool) -> bool {
        let ir::Condition::Compare {
            left: ir::Expr::CountObjects(objects),
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Equal,
                    value: ir::Expr::Constant(0),
                },
        } = condition
        else {
            return false;
        };
        matches!(objects.as_ref(), ir::ObjectSet::Matching { objects, filter }
            if matches!(objects.as_ref(), ir::ObjectSet::EventGroup) && member(filter))
    }
    let ir::Condition::AnyOf(parts) = condition else {
        return false;
    };
    let [first, second] = parts.as_slice() else {
        return false;
    };
    none(first, |filter| {
        matches!(filter, ir::ObjectFilter::Condition(inner)
            if matches!(inner.as_ref(), ir::Condition::Not(spent) if no_mana_spent(spent)))
    }) && none(second, |filter| {
        matches!(
            filter,
            ir::ObjectFilter::Cast {
                by: None,
                from: None
            }
        )
    })
}

/// "No mana was spent to cast it", of the candidate.
fn no_mana_spent(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::ManaSpent {
                filter: ir::SpentManaFilter {
                    colors: None,
                    snow: false,
                },
                aggregation: ir::SpentManaAggregation::Count,
                ..
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::Constant(0),
            },
        }
    )
}

fn cast_test(mut filter: &ir::ObjectFilter, optional: Option<OptionalCost>) -> Option<CastTest> {
    let mut negated = false;
    while let ir::ObjectFilter::Not(inner) = filter {
        filter = inner;
        negated = !negated;
    }
    let fact = if let ir::ObjectFilter::AnyOf(parts) = filter {
        held_or_revealed(parts, optional).or_else(|| arrived(parts))?
    } else if let ir::ObjectFilter::Cast { by, from } = filter {
        cast_origin(by.as_ref(), from.as_ref())?
    } else if let ir::ObjectFilter::State(state) = filter {
        if matches!(state, ir::ObjectState::Bargained) {
            CastFact::Bargained
        } else if matches!(state, ir::ObjectState::Foretold) {
            CastFact::Foretold
        } else if let ir::ObjectState::CostPaid(cost) = state {
            CastFact::CostPaid(cost_kind(*cost, optional)?)
        } else {
            return None;
        }
    } else {
        return None;
    };
    Some(CastTest { fact, negated })
}

/// "If you revealed a Dragon card or controlled a Dragon as you cast this
/// spell", beside the optional cost that reveals such a card.
fn held_or_revealed(
    parts: &[ir::ObjectFilter],
    optional: Option<OptionalCost>,
) -> Option<CastFact> {
    let [
        ir::ObjectFilter::Condition(controlled),
        ir::ObjectFilter::Condition(revealed),
    ] = parts
    else {
        return None;
    };
    let ir::Condition::AsCast {
        player: ir::PlayerRef::AbilityController,
        action: ir::AsCastAction::Controlled(_),
    } = controlled.as_ref()
    else {
        return None;
    };
    let ir::Condition::AsCast {
        player: ir::PlayerRef::AbilityController,
        action: ir::AsCastAction::Revealed(ir::ObjectFilter::Subtype(subtype)),
    } = revealed.as_ref()
    else {
        return None;
    };
    matches!(optional, Some(OptionalCost::Reveal(paid))
        if super::vocabulary::creature_type_name(subtype) == Some(paid))
    .then_some(CastFact::HeldOrPaid)
}

/// A scoped rule can state both facts directly about the caster. The
/// payment is evidence of a reveal only for the optional cost that reveals
/// one card of exactly the requested type. Keep the battlefield set itself
/// for the end-of-cast observation (rule 601.2i).
pub(super) fn as_cast_pair(
    condition: &ir::Condition,
    optional: Option<OptionalCost>,
) -> Option<&ir::ObjectSet> {
    let ir::Condition::AnyOf(parts) = condition else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    [(first, second), (second, first)]
        .into_iter()
        .find_map(|(controlled, revealed)| {
            let ir::Condition::AsCast {
                player: ir::PlayerRef::AbilityController,
                action: ir::AsCastAction::Controlled(objects),
            } = controlled
            else {
                return None;
            };
            let ir::Condition::AsCast {
                player: ir::PlayerRef::AbilityController,
                action: ir::AsCastAction::Revealed(ir::ObjectFilter::Subtype(subtype)),
            } = revealed
            else {
                return None;
            };
            let Some(OptionalCost::Reveal(paid)) = optional else {
                return None;
            };
            (super::vocabulary::creature_type_name(subtype) == Some(paid)
                && matches!(
                    objects,
                    ir::ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        ..
                    }
                ))
            .then_some(objects)
        })
}

/// The test of the condition "if you revealed a Dragon card or controlled a
/// Dragon as you cast this spell". It is one filter of the source, or two
/// conditions about it, as the reading of the sentence left it.
pub(super) fn held_condition(
    condition: &ir::Condition,
    optional: Option<OptionalCost>,
) -> Option<CastTest> {
    let fact = if let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::AnyOf(parts),
    } = condition
    {
        held_or_revealed(parts, optional)?
    } else if as_cast_pair(condition, optional).is_some() {
        CastFact::HeldOrPaid
    } else if let ir::Condition::AnyOf(parts) = condition {
        let [first, second] = parts.as_slice() else {
            return None;
        };
        held_or_revealed(&[about_source(first)?, about_source(second)?], optional)?
    } else {
        return None;
    };
    Some(CastTest {
        fact,
        negated: false,
    })
}

fn about_source(condition: &ir::Condition) -> Option<ir::ObjectFilter> {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter,
    } = condition
    else {
        return None;
    };
    Some(filter.clone())
}

/// "When it enters, draw a card. If it entered from your library or was cast
/// from your library, draw two cards instead." The fact of the arrival never
/// changes (rule 400.7d), so the branch is two abilities with opposite "if"
/// conditions, of which exactly one triggers.
pub(super) fn entry_branches(ability: &ir::Ability) -> Option<[ir::Ability; 2]> {
    let ir::Ability::Triggered {
        announcement,
        event,
        intervening_if: None,
        limits:
            limits @ ir::TriggerLimits {
                per_turn: None,
                total: None,
            },
        body,
        resolution_exception: None,
    } = ability
    else {
        return None;
    };
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Source,
        filter: ir::ObjectFilter::AnyOf(parts),
    } = condition
    else {
        return None;
    };
    if arrived(parts).is_none()
        || otherwise.instructions.is_empty()
        || !announcement.targets.is_empty()
        || announcement.modes.is_some()
    {
        return None;
    }
    let branch = |condition: ir::Condition, body: &ir::Program| ir::Ability::Triggered {
        announcement: announcement.clone(),
        event: event.clone(),
        intervening_if: Some(condition),
        limits: limits.clone(),
        body: body.clone(),
        resolution_exception: None,
    };
    Some([
        branch(condition.clone(), then),
        branch(ir::Condition::Not(Box::new(condition.clone())), otherwise),
    ])
}

/// "If it entered from your graveyard or you cast it from your graveyard"
/// (CR 400.7d): both halves name one zone of the same players.
fn arrived(parts: &[ir::ObjectFilter]) -> Option<CastFact> {
    let [
        ir::ObjectFilter::EnteredFrom(ir::ZoneScope::Players {
            zone: entered,
            players: entered_of,
        }),
        ir::ObjectFilter::Cast {
            by,
            from: Some(ir::ZoneScope::Players { zone, players }),
        },
    ] = parts
    else {
        return None;
    };
    let by_controller = by.is_some();
    if by
        .as_ref()
        .is_some_and(|by| !matches!(by, ir::PlayerSet::One(ir::PlayerRef::AbilityController)))
    {
        return None;
    }
    let own = if [entered_of, players]
        .iter()
        .all(|set| matches!(set, ir::PlayerSet::All))
    {
        false
    } else if [entered_of, players]
        .iter()
        .all(|set| matches!(set, ir::PlayerSet::One(ir::PlayerRef::AbilityController)))
    {
        true
    } else {
        return None;
    };
    let zone = if matches!(
        (entered, zone),
        (ir::EventZone::Graveyard, ir::EventZone::Graveyard)
    ) {
        ArrivalZone::Graveyard
    } else if matches!(
        (entered, zone),
        (ir::EventZone::Library, ir::EventZone::Library)
    ) {
        ArrivalZone::Library
    } else {
        return None;
    };
    Some(CastFact::Arrived {
        zone,
        own,
        by_controller,
    })
}

fn cost_kind(cost: ir::CastCost, optional: Option<OptionalCost>) -> Option<CastCostKind> {
    match cost {
        ir::CastCost::Surge => Some(CastCostKind::Surge),
        ir::CastCost::Sneak => Some(CastCostKind::Sneak),
        ir::CastCost::Spectacle => Some(CastCostKind::Spectacle),
        ir::CastCost::Emerge => Some(CastCostKind::Emerge),
        ir::CastCost::Madness => Some(CastCostKind::Madness),
        // Only the optional cost that the face prints is recorded; a cost
        // with a choice between parts is not.
        ir::CastCost::Additional => optional.map(|_| CastCostKind::Additional),
        // Prowl and web-slinging keep their own readings. The engine records
        // no single fact for teamwork.
        ir::CastCost::Prowl | ir::CastCost::WebSlinging | ir::CastCost::Teamwork => None,
    }
}

fn cast_origin(by: Option<&ir::PlayerSet>, from: Option<&ir::ZoneScope>) -> Option<CastFact> {
    let by_controller = by.is_some();
    if by.is_some_and(|by| !matches!(by, ir::PlayerSet::One(ir::PlayerRef::AbilityController))) {
        return None;
    }
    let origin = match from {
        None => CastOrigin::Anywhere,
        Some(ir::ZoneScope::Shared(zone)) => {
            if !matches!(zone, ir::EventZone::Exile) {
                return None;
            }
            CastOrigin::Exile
        }
        Some(ir::ZoneScope::Players { zone, players }) => {
            let owner = if matches!(players, ir::PlayerSet::All) {
                CastOriginOwner::Any
            } else if matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            ) {
                CastOriginOwner::Controller
            } else if matches!(players, ir::PlayerSet::One(ir::PlayerRef::CasterOf(spell))
                if matches!(spell.as_ref(), ir::ObjectRef::Candidate))
            {
                CastOriginOwner::Caster
            } else {
                return None;
            };
            if matches!(zone, ir::EventZone::Graveyard) {
                CastOrigin::Graveyard(owner)
            } else if matches!(zone, ir::EventZone::Hand) {
                // A hand is private. A reading that names neither its owner
                // nor the caster has lost the printed "you".
                if owner == CastOriginOwner::Any && !by_controller {
                    return None;
                }
                CastOrigin::Hand(owner)
            } else {
                return None;
            }
        }
    };
    Some(CastFact::Cast {
        origin,
        by_controller,
    })
}

#[cfg(test)]
mod held_tests {
    use super::{CastFact, OptionalCost, held_condition, ir};

    #[test]
    fn direct_as_cast_facts_require_the_matching_optional_reveal() {
        let mut condition: ir::Condition = serde_json::from_value(serde_json::json!({
            "kind": "AnyOf",
            "args": [
                {"kind":"AsCast", "args":{
                    "player":{"kind":"AbilityController"},
                    "action":{"Controlled":{"kind":"Zone", "args":{
                        "scope":{"Shared":"Battlefield"},
                        "kind":"Permanent",
                        "filter":{"kind":"Subtype","args":"Goblin"}
                    }}}
                }},
                {"kind":"AsCast", "args":{
                    "player":{"kind":"AbilityController"},
                    "action":{"Revealed":{"kind":"Subtype","args":"Goblin"}}
                }}
            ]
        }))
        .unwrap();
        let paid = Some(OptionalCost::Reveal("Goblin"));
        assert_eq!(
            held_condition(&condition, paid).unwrap().fact,
            CastFact::HeldOrPaid
        );
        assert!(held_condition(&condition, None).is_none());
        assert!(held_condition(&condition, Some(OptionalCost::Other)).is_none());
        assert!(held_condition(&condition, Some(OptionalCost::Reveal("Elf"))).is_none());
        if let ir::Condition::AnyOf(parts) = &mut condition {
            parts.reverse();
        }
        assert!(held_condition(&condition, paid).is_some());
        if let ir::Condition::AnyOf(parts) = &mut condition {
            parts.pop();
        }
        assert!(held_condition(&condition, paid).is_none());
    }
}
