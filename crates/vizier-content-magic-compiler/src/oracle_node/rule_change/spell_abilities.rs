//! Owner of the static rules that give abilities to spells (rules 601.2,
//! 611.3 and 702). The rule is a standing `ChangeSpell` rule. The engine
//! reads it as the spell is paid for, or while the spell is on the stack.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    CastOrigin, NextSpell, Operation, Program, ProgramKind, ProhibitedPlayers, SpellAbility,
    SpellAffinity, SpellChange, SpellFrequency, StandingSpan, StandingSpells, ValueType,
    history_predicate,
};

use super::prohibition::{described_for, prohibited};
use crate::oracle_node::bindings::{Bindings, Scope, SourceBinding};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability, Refused};
use crate::oracle_node::{filter, mechanic_cast};

const TYPE: &str = "PlayerRule";

fn refuse(lowering: &mut Lowering, rule: &ir::PlayerRule, gap: &'static str) -> Refused {
    lowering.refuse(TYPE, rule, NodeCapability::Engine(gap))
}

/// The abilities that the engine reads from a static rule. A cascade or a
/// storm is a trigger of the spell, which `spell_trigger_grant` links; each
/// instance of one counts (rules 702.40b and 702.85c).
fn changes(abilities: &ir::Operand) -> Option<Vec<SpellChange>> {
    let ir::Operand::List(items) = abilities else {
        return None;
    };
    let mut changes = Vec::new();
    for item in items {
        let ir::Operand::Term {
            family,
            form,
            operands,
        } = item
        else {
            return None;
        };
        if family != "SpellEffect" {
            return None;
        }
        // The linked trigger of a replicate reads its cost.
        if form == "Replicate" && matches!(operands.as_slice(), [ir::Operand::Cost(_)]) {
            changes.push(SpellChange::GrantAbility(SpellAbility::Replicate));
            continue;
        }
        // The linked trigger of a ripple reads its count.
        if form == "Ripple" && operands.len() == 1 {
            changes.push(SpellChange::GrantAbility(SpellAbility::Ripple));
            continue;
        }
        if form == "Casualty"
            && let [ir::Operand::Number(ir::Expr::Constant(power))] = operands.as_slice()
        {
            let power = u16::try_from(*power).ok().filter(|power| *power > 0)?;
            changes.push(SpellChange::GrantAbility(SpellAbility::Casualty(power)));
            continue;
        }
        if !operands.is_empty() {
            return None;
        }
        let change = match form.as_str() {
            "CantBeCountered" => SpellChange::CantBeCountered,
            "Convoke" => SpellChange::GrantAbility(SpellAbility::Convoke),
            "Delve" => SpellChange::GrantAbility(SpellAbility::Delve),
            "Improvise" => SpellChange::GrantAbility(SpellAbility::Improvise),
            "Cascade" => SpellChange::GrantAbility(SpellAbility::Cascade),
            "Storm" => SpellChange::GrantAbility(SpellAbility::Storm),
            "Demonstrate" => SpellChange::GrantAbility(SpellAbility::Demonstrate),
            "Rebound" => SpellChange::GrantAbility(SpellAbility::Rebound),
            _ => return None,
        };
        if changes.contains(&change) && !change.grants_trigger() {
            return None;
        }
        changes.push(change);
    }
    (!changes.is_empty()).then_some(changes)
}

fn named_zone(zone: &ir::EventZone) -> Option<CastOrigin> {
    match zone {
        ir::EventZone::Hand => Some(CastOrigin::Hand),
        ir::EventZone::Exile => Some(CastOrigin::Exile),
        ir::EventZone::Graveyard => Some(CastOrigin::Graveyard),
        ir::EventZone::Battlefield
        | ir::EventZone::Library
        | ir::EventZone::Stack
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => None,
    }
}

/// The description of the spells apart from the zone that they are cast from,
/// and that zone. The zone is a fact of the cast and not of the spell, so the
/// rule keeps it apart. It is named once: by the rule or by one part of the
/// filter.
pub(in crate::oracle_node) fn split_origin(
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
) -> Option<(ir::ObjectFilter, Option<CastOrigin>)> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = spells {
        parts.as_slice()
    } else {
        std::slice::from_ref(spells)
    };
    let mut origin = match from {
        Some(zone) => Some(named_zone(zone)?),
        None => None,
    };
    let mut rest = Vec::new();
    for part in parts {
        let ir::ObjectFilter::Cast {
            by,
            from: Some(zone),
        } = part
        else {
            rest.push(part.clone());
            continue;
        };
        // The rule's players cast the spell already.
        let same_caster = by.as_ref().is_none_or(|by| {
            matches!(
                (players, by),
                (
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                )
            )
        });
        let zone_origin = match zone {
            ir::ZoneScope::Shared(ir::EventZone::Exile) => CastOrigin::Exile,
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            } if matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            ) =>
            {
                CastOrigin::Graveyard
            }
            ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            } if matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            ) =>
            {
                CastOrigin::Hand
            }
            ir::ZoneScope::Shared(..) | ir::ZoneScope::Players { .. } => return None,
        };
        if origin.is_some() || !same_caster {
            return None;
        }
        origin = Some(zone_origin);
    }
    let spells = if rest.len() > 1 {
        ir::ObjectFilter::AllOf(rest)
    } else {
        rest.pop().unwrap_or(ir::ObjectFilter::Any)
    };
    Some((spells, origin))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    spells: &ir::ObjectFilter,
    from: Option<&ir::EventZone>,
    nth_each_turn: Option<&ir::Expr>,
    abilities: &ir::Operand,
) -> Lowered<Program> {
    let Some(named) = prohibited(players) else {
        return Err(refuse(
            lowering,
            rule,
            "no granted spell ability for this set of players",
        ));
    };
    let ordinal = "no granted spell ability for one spell by its ordinal";
    let frequency = match nth_each_turn {
        None => SpellFrequency::Every,
        Some(ir::Expr::Constant(1)) => SpellFrequency::FirstEachTurn,
        Some(_) => return Err(refuse(lowering, rule, ordinal)),
    };
    let Some(changes) = changes(abilities) else {
        return Err(refuse(lowering, rule, "no rule grants spells this ability"));
    };
    let Some((spells, origin)) = split_origin(players, spells, from) else {
        return Err(refuse(
            lowering,
            rule,
            "no granted spell ability reads this origin of a spell",
        ));
    };
    let mut scope = Scope::default();
    let reads_it = |predicate: &_| {
        vizier_content_magic::granted_spell_predicate_is_supported(predicate, &changes)
    };
    let (predicate, inputs) = described_for(lowering, &mut scope, &spells, reads_it, |lowering| {
        refuse(lowering, rule, "no granted spell ability reads this filter")
    })?;
    // A recorded cast keeps fewer facts than the spell that is cast. It keeps
    // the zone that the spell left, which names no owner of a graveyard.
    if frequency == SpellFrequency::FirstEachTurn
        && (!matches!(origin, None | Some(CastOrigin::Exile))
            || !predicate.as_ref().is_none_or(history_predicate))
    {
        return Err(refuse(lowering, rule, ordinal));
    }
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(NextSpell {
            predicate,
            this_turn: false,
            standing: Some(StandingSpells {
                players: named,
                frequency,
                origin,
                span: StandingSpan::Static,
            }),
            origin: None,
        }),
        changes,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// The abilities that a static ability grants to a set of spells. These are
/// the ones that the cost or the payment of a spell reads. `None` is another
/// change.
fn granted(lowering: &mut Lowering, changes: &[ir::Change]) -> Option<Lowered<Vec<SpellChange>>> {
    let mut granted = Vec::new();
    for change in changes {
        let ir::Change::GrantAbility(ability) = change else {
            return None;
        };
        let ir::Ability::Mechanic {
            mechanic,
            cost,
            amount,
            filter,
        } = ability.as_ref()
        else {
            return None;
        };
        // A fixed alternative is a standing grant. The player and spell
        // filter are bound by lower_set, and damage history is read at cast.
        if matches!(mechanic, ir::Mechanic::Prowl | ir::Mechanic::Freerunning) {
            let cost = cost.as_ref()?;
            if filter.is_some()
                || amount.is_some()
                || changes.len() != 1
                || !matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols)] if !symbols.is_empty())
            {
                return None;
            }
            let (mana, other) = super::offered_cost::permission_price(cost)?;
            if !other.is_empty() {
                return None;
            }
            let ability = if matches!(mechanic, ir::Mechanic::Prowl) {
                SpellAbility::Prowl(mana)
            } else {
                SpellAbility::Freerunning(mana)
            };
            granted.push(SpellChange::GrantAbility(ability));
            continue;
        }
        // A replicate states a cost, which its linked trigger reads. The
        // engine reads an emerge cost that is the mana cost of the spell.
        let states_cost = if matches!(mechanic, ir::Mechanic::Replicate) {
            cost.is_some()
        } else if matches!(mechanic, ir::Mechanic::Emerge) {
            cost.as_ref().is_some_and(|cost| {
                matches!(
                    cost.parts.as_slice(),
                    [ir::CostPart::ManaCostOf(ir::ObjectRef::Source)]
                )
            })
        } else {
            cost.is_none()
        };
        // Only a ripple states a count, which its linked trigger reads.
        if !states_cost || amount.is_some() != matches!(mechanic, ir::Mechanic::Ripple) {
            return None;
        }
        let ability = if matches!(mechanic, ir::Mechanic::Affinity) {
            let quality = mechanic_cast::affinity_quality(lowering, filter.as_ref()?);
            SpellAbility::Affinity(match quality {
                Ok(crate::AffinityQuality::PermanentType(kind)) => {
                    SpellAffinity::PermanentType(kind.runtime_bit())
                }
                Ok(crate::AffinityQuality::Subtype(name)) => SpellAffinity::Subtype(name),
                Ok(crate::AffinityQuality::Tokens) => SpellAffinity::Tokens,
                Err(refused) => return Some(Err(refused)),
            })
        } else if filter.is_some() {
            return None;
        } else if matches!(mechanic, ir::Mechanic::Convoke) {
            SpellAbility::Convoke
        } else if matches!(mechanic, ir::Mechanic::Delve) {
            SpellAbility::Delve
        } else if matches!(mechanic, ir::Mechanic::Improvise) {
            SpellAbility::Improvise
        } else if matches!(mechanic, ir::Mechanic::Undaunted) {
            SpellAbility::Undaunted
        } else if matches!(mechanic, ir::Mechanic::Cascade) {
            SpellAbility::Cascade
        } else if matches!(mechanic, ir::Mechanic::Storm) {
            SpellAbility::Storm
        } else if matches!(mechanic, ir::Mechanic::Demonstrate) {
            SpellAbility::Demonstrate
        } else if matches!(mechanic, ir::Mechanic::Ripple) {
            SpellAbility::Ripple
        } else if matches!(mechanic, ir::Mechanic::Rebound) {
            SpellAbility::Rebound
        } else if matches!(mechanic, ir::Mechanic::Replicate) {
            SpellAbility::Replicate
        } else if matches!(mechanic, ir::Mechanic::Emerge) {
            SpellAbility::Emerge
        } else {
            return None;
        };
        let change = SpellChange::GrantAbility(ability);
        if granted.contains(&change) && !change.grants_trigger() {
            return None;
        }
        granted.push(change);
    }
    (!granted.is_empty()).then_some(Ok(granted))
}

/// The first such spell that the controller casts each turn (rule 601.2a).
/// `None` is another description.
fn first_each_turn(filter: &ir::ObjectFilter) -> Option<&ir::ObjectFilter> {
    let ir::ObjectFilter::NthCast {
        ordinal,
        spells,
        by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        scope: ir::CastScope::Turn,
    } = filter
    else {
        return None;
    };
    matches!(ordinal, ir::Expr::Constant(1)).then_some(spells.as_ref())
}

/// The excluded hand belongs to the caster of the candidate, regardless
/// of which player owns the card.
fn outside_caster_hand(filter: &ir::ObjectFilter) -> bool {
    matches!(filter, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::Cast {
            by: None,
            from: Some(ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(ir::PlayerRef::CasterOf(candidate)),
            }),
        } if matches!(candidate.as_ref(), ir::ObjectRef::Candidate)))
}

/// The description of "spells you cast" without the words that name its
/// caster. `None` is a set of spells which its controller need not cast.
pub(in crate::oracle_node) fn cast_by_controller(
    filter: &ir::ObjectFilter,
) -> Option<ir::ObjectFilter> {
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut rest = Vec::new();
    let mut cast = false;
    for part in parts {
        if let ir::ObjectFilter::Cast {
            by: Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            from,
        } = part
        {
            cast = true;
            if from.is_none() {
                continue;
            }
        }
        rest.push(part.clone());
    }
    cast.then(|| {
        if rest.len() > 1 {
            ir::ObjectFilter::AllOf(rest)
        } else {
            rest.pop().unwrap_or(ir::ObjectFilter::Any)
        }
    })
}

/// "Instant and sorcery spells": a description by card types alone names no
/// player, so it is of the spells of each player (rule 611.3a).
fn of_each_player(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AnyOf(parts) | ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().all(of_each_player)
    } else {
        matches!(filter, ir::ObjectFilter::CardType(_))
    }
}

/// "Creature spells you cast have convoke": the same standing rule, written
/// as a static ability over a set of spells (rules 601.2 and 702.51a).
/// `None` is another set or another change.
pub(in crate::oracle_node) fn lower_set(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
) -> Option<Lowered<Program>> {
    let ir::EffectSubjects::Objects(
        objects @ ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            kind: ir::ObjectKind::Spell,
            filter,
        },
    ) = affected
    else {
        return None;
    };
    let you = ir::PlayerSet::One(ir::PlayerRef::AbilityController);
    let (spells, frequency, players, named) = if let Some(first) = first_each_turn(filter) {
        (
            first.clone(),
            SpellFrequency::FirstEachTurn,
            you,
            ProhibitedPlayers::Controller,
        )
    } else if let Some(spells) = cast_by_controller(filter) {
        (
            spells,
            SpellFrequency::Every,
            you,
            ProhibitedPlayers::Controller,
        )
    } else if of_each_player(filter) {
        (
            filter.clone(),
            SpellFrequency::Every,
            ir::PlayerSet::All,
            ProhibitedPlayers::EachPlayer,
        )
    } else {
        return None;
    };
    let (spells, origin) =
        if frequency == SpellFrequency::FirstEachTurn && outside_caster_hand(&spells) {
            (ir::ObjectFilter::Any, Some(CastOrigin::OutsideHand))
        } else {
            split_origin(&players, &spells, None)?
        };
    let changes = match granted(lowering, changes)? {
        Ok(changes) => changes,
        Err(refused) => return Some(Err(refused)),
    };
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("no granted spell ability reads this filter"),
        )
    };
    // A counted cascade bound is read at cast collection. The outer static
    // owner supplies any guard on this contribution.
    let counted = frequency == SpellFrequency::Every
        && named == ProhibitedPlayers::Controller
        && origin == Some(CastOrigin::Hand)
        && lowering
            .trial(|lowering| {
                let mut probe = Scope::default();
                probe.bindings.source = SourceBinding::Available;
                filter::lower_reading(
                    lowering,
                    &mut probe,
                    filter::Reads {
                        source: true,
                        card_subtypes: true,
                        rule_bounds: true,
                        ..filter::Reads::default()
                    },
                    &spells,
                )
            })
            .is_some_and(|probe| {
                matches!(probe.inputs.as_slice(), [filter::Input::Counted(_)])
                    && probe.predicate.as_ref().is_some_and(|predicate| {
                        vizier_content_magic::counted_cascade_predicate_is_supported(
                            predicate, &changes,
                        )
                    })
            });
    let mut scope = Scope::default();
    let paid = frequency == SpellFrequency::FirstEachTurn
        && matches!(&spells, ir::ObjectFilter::ManaSpentFrom(source)
            if matches!(source.as_ref(), ir::ObjectFilter::Subtype(
                oracle_ir_grammar::model::mtg_types::SubType::Treasure)));
    let described = if counted {
        scope.emitter.read_only();
        scope.bindings = Bindings::with_source();
        let source = scope.source_object();
        let controller = scope.controller();
        let result = filter::lower_reading(
            lowering,
            &mut scope,
            filter::Reads {
                source: true,
                card_subtypes: true,
                rule_numbers: true,
                ..filter::Reads::default()
            },
            &spells,
        );
        result.and_then(|lowered| {
            let valid_input = matches!(lowered.inputs.as_slice(),
                [filter::Input::Register(register)] if register.value_type == ValueType::Int
                    && Some(*register) != source && *register != controller);
            let valid_predicate = lowered.predicate.as_ref().is_some_and(|predicate| {
                vizier_content_magic::counted_cascade_predicate_is_supported(predicate, &changes)
            });
            let prefix = scope.emitter.clone().finish(ProgramKind::TriggerCondition);
            let expected: Vec<_> = source.into_iter().chain([controller]).collect();
            if source.is_none()
                || !valid_input
                || !valid_predicate
                || prefix.parameters != expected
                || !vizier_content_magic::guards_declared_rule(&prefix)
            {
                return Err(refuse(lowering));
            }
            let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
            Ok((lowered.predicate, inputs))
        })
    } else {
        let reads_it = |predicate: &_| {
            paid || vizier_content_magic::granted_spell_predicate_is_supported(predicate, &changes)
        };
        described_for(lowering, &mut scope, &spells, reads_it, refuse)
    };
    let (predicate, inputs) = match described {
        Ok(described) => described,
        Err(refused) => return Some(Err(refused)),
    };
    let next = NextSpell {
        predicate,
        this_turn: false,
        standing: Some(StandingSpells {
            players: named,
            frequency,
            origin,
            span: StandingSpan::Static,
        }),
        origin: None,
    };
    if frequency == SpellFrequency::FirstEachTurn
        && !(origin.is_none() && next.predicate.as_ref().is_none_or(history_predicate)
            || origin == Some(CastOrigin::OutsideHand) && next.first_cast_trigger(&changes)
            || paid && next.first_paid_cast(&changes))
    {
        return Some(Err(refuse(lowering)));
    }
    scope.emitter.push(Operation::ChangeSpell {
        inputs,
        next: Some(next),
        changes,
    });
    Some(Ok(scope
        .emitter
        .finish(ProgramKind::ContinuousContribution)))
}

#[cfg(test)]
#[path = "spell_abilities_tests.rs"]
mod tests;
