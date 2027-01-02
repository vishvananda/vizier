//! Owner of the costs an activated ability pays beyond mana and `{T}`:
//! sacrificing another permanent, discarding, removing counters from the
//! source and paying life (rule 118, 602.2).
//!
//! The catalog holds these as `AdditionalCostSpec` on the ability and as the
//! activation's `source_counter_cost`; the engine pays them as the ability is
//! activated (rule 602.2b), so an activation whose cost cannot be paid is not
//! legal (rule 118.3).

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType};
use vizier_content_magic::{BeholdQuality, NumberQuery, RegionCardType, RevealedCard};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter::{self, Input};
use super::vocabulary;
use crate::{
    AdditionalCostExtension, AdditionalCostSpec, NumberExpr, SourceCounterCostSpec,
    TargetSpecControllerRelation, TargetSpecPredicate, TargetSpecPredicateInput,
};

const TYPE: &str = "CostPart";

/// The deployed global cost restrictions count printed black mana symbols.
/// Keep the count source distinct until the spell or activation consumer
/// has checked its own subject.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SwampSacrificeCount {
    AffectedManaCost,
    ActivationCost,
}

pub(super) fn repeated_swamp_sacrifice(cost: &ir::Cost) -> Option<SwampSacrificeCount> {
    let [ir::CostPart::Repeated { part, times }] = cost.parts.as_slice() else {
        return None;
    };
    if !matches!(
        part.as_ref(),
        ir::CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects: ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ir::ObjectFilter::Subtype(SubType::Swamp),
            },
        }
    ) {
        return None;
    }
    if let ir::Expr::CountManaSymbols { objects, colors } = times {
        if colors.as_slice() == [ir::ManaColor::Black]
            && matches!(
                objects.as_ref(),
                ir::ObjectSet::One(ir::ObjectRef::Affected)
            )
        {
            return Some(SwampSacrificeCount::AffectedManaCost);
        }
    } else if let ir::Expr::ActivationCostSymbols(colors) = times
        && colors.as_slice() == [ir::ManaColor::Black]
    {
        return Some(SwampSacrificeCount::ActivationCost);
    }
    None
}

pub(super) fn attached_controller(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::ControllerOf(object)
        if matches!(object.as_ref(), ir::ObjectRef::AttachedTo(source)
            if matches!(source.as_ref(), ir::ObjectRef::Source)))
}

/// Payment contracts implemented by the attached restriction special action.
pub(super) fn ignore_payment(cost: &ir::Cost) -> Option<bool> {
    match cost.parts.as_slice() {
        [
            ir::CostPart::Sacrifice {
                objects:
                    ir::ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        filter: ir::ObjectFilter::Any,
                    },
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            },
        ] => Some(true),
        [
            ir::CostPart::Move {
                selections,
                destination,
            },
        ] => {
            if !matches!(destination, ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp, arrival,
            } if arrival.counters.is_empty() && arrival.states.is_empty())
            {
                return None;
            }
            let [
                ir::CostObjectSelection {
                    objects:
                        ir::ObjectSet::Zone {
                            kind: ir::ObjectKind::Card,
                            scope:
                                ir::ZoneScope::Players {
                                    players: ir::PlayerSet::One(owner),
                                    zone: ir::EventZone::Graveyard,
                                },
                            filter: ir::ObjectFilter::Any,
                        },
                    choose: Some(ir::Count::Exactly(ir::Expr::Constant(3))),
                },
            ] = selections.as_slice()
            else {
                return None;
            };
            attached_controller(owner).then_some(false)
        }
        _ => None,
    }
}

/// A dynamic payment reads the mana cost of the ability's own source.
pub(super) fn source_mana_cost(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::ManaCostOf(ir::ObjectRef::Source)]
    )
}

/// One exact selection from the paying player's graveyard, moved face
/// up into exile. Escape, splice and activation costs narrow the filter.
pub(crate) fn graveyard_exile<'a>(
    selections: &'a [ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<(&'a ir::ObjectFilter, u16)> {
    let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects:
                ir::ObjectSet::Zone {
                    scope:
                        ir::ZoneScope::Players {
                            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                            zone: ir::EventZone::Graveyard,
                        },
                    kind: ir::ObjectKind::Card,
                    filter,
                },
        },
    ] = selections
    else {
        return None;
    };
    let count = u16::try_from(*count).ok().filter(|count| *count > 0)?;
    Some((filter, count))
}

/// A fixed selection of cards of one permanent type from one graveyard.
/// The payment contract chooses a single owner and retains the exact count.
pub(super) fn constrained_graveyard_exile(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    constraints: &[ir::SelectionConstraint],
    inner: &ir::CostPart,
) -> Lowered<AdditionalCostSpec> {
    if !matches!(
        constraints,
        [ir::SelectionConstraint::CommonProperty(
            ir::DistinctProperty::Owners
        )]
    ) {
        // The payment matches each chosen object alone, so it states no fact
        // about the objects together.
        if matches!(
            constraints,
            [ir::SelectionConstraint::AtRandom | ir::SelectionConstraint::CanMoveTo { .. }]
        ) {
            return slot(lowering, part, "single graveyard owner constraint");
        }
        return Err(lowering.refuse(
            TYPE,
            part,
            NodeCapability::Engine("a cost that constrains the chosen objects together"),
        ));
    }
    let ir::CostPart::Move {
        selections,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
    } = inner
    else {
        return slot(lowering, part, "single graveyard exile destination");
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return slot(lowering, part, "single graveyard exile arrival");
    }
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects:
                ir::ObjectSet::Matching {
                    objects,
                    filter: ir::ObjectFilter::OwnedBy(ir::PlayerSet::All),
                },
        },
    ] = selections.as_slice()
    else {
        return slot(lowering, part, "single graveyard selection");
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::All,
                zone: ir::EventZone::Graveyard,
            },
        filter: ir::ObjectFilter::CardType(kind),
    } = objects.as_ref()
    else {
        return slot(lowering, part, "single graveyard card pool");
    };
    let Some(kind) = vocabulary::permanent_type(kind) else {
        return slot(lowering, part, "single graveyard card type");
    };
    let Some(count) = u16::try_from(*count)
        .ok()
        .filter(|n| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(n))
    else {
        return slot(lowering, part, "single graveyard count");
    };
    Ok(AdditionalCostSpec::Extension(
        AdditionalCostExtension::ExileCardsFromSingleGraveyard {
            count,
            permanent_types: vec![kind],
        },
    ))
}

/// "Put a card an opponent owns from exile into that player's graveyard"
/// (rules 118.3 and 602.2b).
pub(super) fn exiled_to_graveyard(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    set: &ir::ObjectSet,
) -> Lowered<AdditionalCostSpec> {
    let pool = if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
        kind: ir::ObjectKind::Card,
        filter,
    } = set
    {
        exiled_pool(filter)
    } else {
        None
    };
    pool.map(AdditionalCostSpec::Extension).ok_or_else(|| {
        lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a cost that moves an exiled card of another pool"),
        )
    })
}

/// The exiled cards that the payer chooses from: the cards that opponents
/// own, or the cards that are exiled with the source (rule 607.2a).
fn exiled_pool(filter: &ir::ObjectFilter) -> Option<AdditionalCostExtension> {
    let with_source = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source))
    };
    if matches!(
        filter,
        ir::ObjectFilter::OwnedBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
    ) {
        return Some(AdditionalCostExtension::PutOpponentExiledCardIntoGraveyard);
    }
    if with_source(filter) {
        return Some(AdditionalCostExtension::PutExiledWithSourceIntoGraveyard { creature: false });
    }
    if let ir::ObjectFilter::AllOf(parts) = filter
        && let [ir::ObjectFilter::CardType(CardType::Creature), source] = parts.as_slice()
        && with_source(source)
    {
        return Some(AdditionalCostExtension::PutExiledWithSourceIntoGraveyard { creature: true });
    }
    None
}

/// Exile one matching card from the activating player's graveyard (rules 118.3, 602.2b).
pub(super) fn exile_graveyard_card(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<AdditionalCostSpec> {
    if let [
        ir::CostObjectSelection {
            choose: None,
            objects:
                ir::ObjectSet::Take {
                    objects,
                    count: ir::Expr::Constant(1),
                    from: ir::SequenceEnd::Top,
                },
        },
    ] = selections
        && matches!(destination, ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp, arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty())
        && let ir::ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard,
                },
            kind: ir::ObjectKind::Card,
            filter,
        } = objects.as_ref()
    {
        if matches!(filter, ir::ObjectFilter::Any) {
            return Some(AdditionalCostSpec::Extension(
                AdditionalCostExtension::ExileTopCardOfYourGraveyard,
            ));
        }
        if let ir::ObjectFilter::CardType(card_type) = filter {
            return vocabulary::permanent_type(card_type).map(|card_type| {
                AdditionalCostSpec::Extension(
                    AdditionalCostExtension::ExileTopTypedCardOfYourGraveyard(card_type),
                )
            });
        }
    }
    let (filter, count) = graveyard_exile(selections, destination)?;
    let (pool, another) = split_another(filter);
    // A count or "another" needs the counted payment; one card of a fixed
    // pool keeps the single-card exile forms.
    if count != 1 || another {
        return counted_graveyard_exile(pool, count, another);
    }
    if matches!(filter, ir::ObjectFilter::Any) {
        counted_graveyard_exile(filter, 1, false)
    } else if let ir::ObjectFilter::Subtype(kind) = filter {
        Some(AdditionalCostSpec::Exile(TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types: Vec::new(),
            required_supertypes: Vec::new(),
            required_subtypes: vec![vocabulary::permanent_subtype_name(kind)?.to_owned()],
        }))
    } else if let ir::ObjectFilter::CardType(kind) = filter {
        if let Some(kind) = vocabulary::permanent_type(kind) {
            Some(AdditionalCostSpec::Exile(
                TargetSpecPredicate::SourceControllerZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    card_types: vec![kind],
                },
            ))
        } else {
            Some(AdditionalCostSpec::Exile(
                TargetSpecPredicate::SourceControllerZoneCardTypes {
                    zone: crate::AbilityZone::Graveyard,
                    card_types: vec![vocabulary::zone_card_type_name(kind)?],
                },
            ))
        }
    } else if let ir::ObjectFilter::AnyOf(alternatives) = filter {
        if !(2..=8).contains(&alternatives.len()) {
            return None;
        }
        let card_types = alternatives
            .iter()
            .map(|filter| {
                if let ir::ObjectFilter::CardType(kind) = filter {
                    vocabulary::zone_card_type_name(kind)
                } else {
                    None
                }
            })
            .collect::<Option<Vec<_>>>()?;
        Some(AdditionalCostSpec::Exile(
            TargetSpecPredicate::SourceControllerZoneCardTypes {
                zone: crate::AbilityZone::Graveyard,
                card_types,
            },
        ))
    } else {
        None
    }
}

/// A casting cost that exiles cards from the caster's graveyard. The spell is
/// on the stack while its costs are paid (601.2a, 601.2h), but the engine
/// keeps it in its old zone until the payment commits, so a spell cast from
/// the graveyard must not be its own payment.
pub(super) fn casting_graveyard_exile(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<AdditionalCostSpec> {
    if let Some(payment) = casting_top_colored_graveyard_exile(selections, destination) {
        return Some(payment);
    }
    let (filter, count) = graveyard_exile(selections, destination)?;
    let (pool, _) = split_another(filter);
    counted_graveyard_exile(pool, count, true)
}

/// Take cards from the ordered, color-filtered graveyard. The spell
/// leaves its old zone when announced and cannot pay for itself (601.2a).
fn casting_top_colored_graveyard_exile(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<AdditionalCostSpec> {
    if !matches!(destination, ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp, arrival,
    } if arrival.counters.is_empty() && arrival.states.is_empty())
    {
        return None;
    }
    let [
        ir::CostObjectSelection {
            choose: None,
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Card,
                    scope:
                        ir::ZoneScope::Players {
                            players: ir::PlayerSet::All,
                            zone: ir::EventZone::Graveyard,
                        },
                    filter: ir::ObjectFilter::InSet(set),
                },
        },
    ] = selections
    else {
        return None;
    };
    let ir::ObjectSet::Take {
        objects,
        count: ir::Expr::Constant(count),
        from: ir::SequenceEnd::Top,
    } = set.as_ref()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
        filter: ir::ObjectFilter::Color(color),
    } = objects.as_ref()
    else {
        return None;
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|count| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count))?;
    let color =
        vocabulary::fixed_color(color).filter(|color| *color != crate::ManaColor::Colorless)?;
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::ExileTopColoredCardsFromYourGraveyard {
            count,
            color,
            exclude_source: true,
        },
    ))
}

#[cfg(test)]
#[path = "cost_top_color_tests.rs"]
mod top_color_tests;

/// The one-card form of an exile from the payer's graveyard, for an amount
/// that the payer or the game fixes. A spell is never its own payment.
pub(super) fn graveyard_exile_each(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
    casting: bool,
) -> Option<AdditionalCostExtension> {
    let (filter, count) = graveyard_exile(selections, destination)?;
    let (pool, another) = split_another(filter);
    let AdditionalCostSpec::Extension(payment) =
        counted_graveyard_exile(pool, count, casting || another)?
    else {
        return None;
    };
    Some(payment)
}

/// Exactly `count` distinct cards of one typed pool from the payer's graveyard.
/// A pool that card types cannot state exactly is refused.
fn counted_graveyard_exile(
    pool: &ir::ObjectFilter,
    count: u16,
    exclude_source: bool,
) -> Option<AdditionalCostSpec> {
    if !(1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&count) {
        return None;
    }
    let card_types = if matches!(pool, ir::ObjectFilter::Any) {
        Vec::new()
    } else if let ir::ObjectFilter::CardType(kind) = pool {
        vec![region_card_type(kind)?]
    } else if let ir::ObjectFilter::AnyOf(alternatives) = pool
        && (2..=8).contains(&alternatives.len())
    {
        alternatives
            .iter()
            .map(|filter| {
                if let ir::ObjectFilter::CardType(kind) = filter {
                    region_card_type(kind)
                } else {
                    None
                }
            })
            .collect::<Option<Vec<_>>>()?
    } else {
        // Every other filter would widen or narrow the pool.
        return None;
    };
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::ExileCardsFromYourGraveyard {
            count,
            card_types,
            exclude_source,
        },
    ))
}

fn region_card_type(kind: &CardType) -> Option<RegionCardType> {
    match kind {
        CardType::Instant => Some(RegionCardType::Instant),
        CardType::Sorcery => Some(RegionCardType::Sorcery),
        CardType::Battle => Some(RegionCardType::Battle),
        CardType::Artifact
        | CardType::Creature
        | CardType::Enchantment
        | CardType::Land
        | CardType::Planeswalker
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Scheme
        | CardType::Vanguard
        | CardType::Rank => vocabulary::permanent_type(kind).map(RegionCardType::Permanent),
    }
}

#[cfg(test)]
#[path = "cost_graveyard_tests.rs"]
mod graveyard_tests;

/// A refusal of a cost part for a reason the catalog's field cannot hold.
fn slot<T>(lowering: &mut Lowering, part: &ir::CostPart, slot: &'static str) -> Lowered<T> {
    Err(lowering.refuse(TYPE, part, NodeCapability::Slot(slot)))
}

/// One fixed positive energy payment, shared by activated and casting costs.
pub fn lower_energy(lowering: &mut Lowering, part: &ir::CostPart) -> Lowered<AdditionalCostSpec> {
    let ir::CostPart::Energy(ir::Expr::Constant(amount)) = part else {
        // `AdditionalCostDefinition::PayPlayerCounters` holds a fixed count.
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("an energy amount that X or the game fixes"),
        ));
    };
    let Some(count) = u16::try_from(*amount).ok().filter(|count| *count > 0) else {
        return slot(lowering, part, "energy cost amount");
    };
    Ok(AdditionalCostSpec::Extension(
        AdditionalCostExtension::PayPlayerCounters {
            counter: crate::CounterKind::Energy,
            count,
        },
    ))
}

/// A sacrifice of objects that no pool describes. A payment chooses from a
/// predicate, so it cannot name the object of an earlier step.
fn unpooled_sacrifice<T>(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    objects: &ir::ObjectSet,
) -> Lowered<T> {
    if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::GrantingObject)) {
        return Err(lowering.refuse("CostPart", part, GRANTER));
    }
    if matches!(objects, ir::ObjectSet::Zone { .. }) {
        return slot(lowering, part, "sacrifice cost selection");
    }
    Err(lowering.refuse(
        "CostPart",
        part,
        NodeCapability::Engine("a sacrifice of the object that an earlier step names"),
    ))
}

/// "Sacrifice a creature", "Sacrifice two Forests" or "Sacrifice another
/// artifact": the player chooses and sacrifices that many permanents they
/// control as the cost is paid (rule 701.21a). The matching permanent may be
/// the ability's source unless the text says "another".
pub fn lower_sacrifice(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    objects: &ir::ObjectSet,
    choose: Option<&ir::Count>,
) -> Lowered<AdditionalCostSpec> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return unpooled_sacrifice(lowering, part, objects);
    };
    // The payer sacrifices only their own permanents, so the controller may
    // be printed or implied.
    if matches!(choose, Some(ir::Count::AnyNumber)) {
        let creature = |filter: &ir::ObjectFilter| {
            matches!(filter, ir::ObjectFilter::CardType(CardType::Creature))
        };
        let you = |filter: &ir::ObjectFilter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        };
        let creatures = creature(filter)
            || matches!(filter, ir::ObjectFilter::AllOf(filters)
                if filters.len() == 2 && filters.iter().any(creature) && filters.iter().any(you));
        let predicate = if creatures {
            TargetSpecPredicate::SourceControllerPermanentTypes(vec![
                crate::PermanentType::Creature,
            ])
        } else {
            let reads = filter::Reads {
                source: true,
                names: true,
                ..filter::Reads::default()
            };
            object_predicate(lowering, filter, reads, "sacrifice cost predicate")?
        };
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificeAnyNumber(predicate),
        ));
    }
    let count = match choose {
        Some(ir::Count::Exactly(ir::Expr::Constant(count))) => {
            u16::try_from(*count).ok().filter(|count| *count > 0)
        }
        Some(
            ir::Count::UpTo(_)
            | ir::Count::AnyNumber
            | ir::Count::All
            | ir::Count::AtLeast(..)
            | ir::Count::AsManyAsCan(..)
            | ir::Count::PerPlayer { .. }
            | ir::Count::Between { .. }
            | ir::Count::Exactly(_),
        )
        | None => None,
    };
    let Some(count) = count else {
        let gap = match choose {
            Some(ir::Count::Exactly(_)) => {
                NodeCapability::Engine("a sacrifice count that X or the game fixes")
            }
            None => NodeCapability::Engine("a sacrifice of every permanent of a pool as a cost"),
            // `SacrificeAnyNumber` has no least or greatest number.
            Some(_) => {
                NodeCapability::Engine("a sacrifice count that the payer chooses within bounds")
            }
        };
        return Err(lowering.refuse("CostPart", part, gap));
    };
    if count == 1
        && let Some(rest) = super::cost_mana_value::split(filter)
    {
        return super::cost_mana_value::sacrifice(lowering, &rest);
    }
    let (pool, another) = split_another(filter);
    let token = token_subtype(lowering, pool)?;
    // "Another" and several tokens of one subtype use the object predicate.
    if (another || token.is_some()) && (count != 1 || (another && token.is_some())) {
        // The object predicate reads the source, so it excludes it itself.
        let reads = filter::Reads {
            source: true,
            names: true,
            ..filter::Reads::default()
        };
        let predicate = object_predicate(lowering, filter, reads, "sacrifice cost predicate")?;
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificePermanents { predicate, count },
        ));
    }
    if let Some(subtype) = token {
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificeTokenSubtype(subtype),
        ));
    }
    let predicate = sacrifice_predicate(lowering, pool)?;
    Ok(match (count, another) {
        (1, false) => AdditionalCostSpec::Sacrifice(predicate),
        (1, true) => AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificeAnotherPermanent(predicate),
        ),
        (count, _) => AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificePermanents {
            predicate,
            count,
        }),
    })
}

/// Fixed selected permanent movements retain the controller, quantity and
/// owner destination. More complex filters require a matching payment slot.
pub(super) fn casting_move(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Lowered<AdditionalCostSpec> {
    controlled_move(lowering, part, selections, destination, false)
}

/// Whether card types alone state the pool.
fn card_types_only(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::Any | ir::ObjectFilter::CardType(_) = filter {
        true
    } else if let ir::ObjectFilter::AnyOf(filters) = filter {
        filters
            .iter()
            .all(|filter| matches!(filter, ir::ObjectFilter::CardType(_)))
    } else {
        false
    }
}

/// What a movement from outside the battlefield still needs. The payment
/// exiles a hand card by one color (`hand_exile_cost_matches`) and moves no
/// library card or spell (`plan_printed_additional_cost`).
fn off_battlefield(objects: &ir::ObjectSet) -> NodeCapability {
    let zone = if let ir::ObjectSet::Take { objects, .. } = objects {
        objects.as_ref()
    } else {
        objects
    };
    let ir::ObjectSet::Zone { scope, filter, .. } = zone else {
        return NodeCapability::Slot("casting movement battlefield");
    };
    let (ir::ZoneScope::Shared(zone) | ir::ZoneScope::Players { zone, .. }) = scope;
    if matches!(zone, ir::EventZone::Graveyard) && !card_types_only(filter) {
        // `exile_cost_object_matches` reads the payer's graveyard, and the
        // counted and any-graveyard payments hold card types alone.
        return NodeCapability::Engine(
            if matches!(
                scope,
                ir::ZoneScope::Players {
                    players: ir::PlayerSet::All,
                    ..
                }
            ) {
                "an exile from any graveyard by more than card types"
            } else {
                "an exile from a graveyard by more than card types"
            },
        );
    }
    match zone {
        ir::EventZone::Hand => {
            NodeCapability::Engine("an exile from hand by more than one fixed color")
        }
        ir::EventZone::Library => NodeCapability::Engine("a cost part that moves library cards"),
        ir::EventZone::Stack => NodeCapability::Engine("a cost part that moves a spell"),
        ir::EventZone::Battlefield
        | ir::EventZone::Graveyard
        | ir::EventZone::Exile
        | ir::EventZone::Command
        | ir::EventZone::Ante
        | ir::EventZone::Outside
        | ir::EventZone::PlanarDeck => NodeCapability::Slot("casting movement battlefield"),
    }
}

/// The gap for a movement whose objects the payer does not choose by count.
fn unchosen_movement(selections: &[ir::CostObjectSelection]) -> NodeCapability {
    match selections {
        [selection]
            if matches!(
                selection.objects,
                ir::ObjectSet::One(ir::ObjectRef::GrantingObject)
            ) =>
        {
            GRANTER
        }
        // `ExileTopCardOfYourGraveyard` reads no quality and no count.
        [selection] if matches!(selection.objects, ir::ObjectSet::Take { .. }) => {
            NodeCapability::Engine("an exile of the top cards of one kind from a graveyard")
        }
        _ => NodeCapability::Engine("a cost movement of objects that no count names"),
    }
}

/// `object_predicates` admits a return whose pool only the engine's object
/// predicate states, which activation payment matches against each permanent.
pub(super) fn controlled_move(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
    object_predicates: bool,
) -> Lowered<AdditionalCostSpec> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects,
        },
    ] = selections
    else {
        let variable = matches!(
            selections,
            [ir::CostObjectSelection {
                choose: Some(_),
                ..
            }]
        );
        let gap = if variable {
            NodeCapability::Engine("a movement count that X or the payer fixes")
        } else {
            unchosen_movement(selections)
        };
        return Err(lowering.refuse("CostPart", part, gap));
    };
    let Some(count) = u16::try_from(*count).ok().filter(|count| *count > 0) else {
        return slot(lowering, part, "casting movement count");
    };
    let Some(filter) = objects.battlefield_filter() else {
        return Err(lowering.refuse("CostPart", part, off_battlefield(objects)));
    };
    let you = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    let exiles = matches!(destination, ir::MovementDestination::Exile { .. });
    let mut compound = false;
    let pool;
    let filter = if you(filter) {
        &Filter::Any
    } else if let Filter::AllOf(filters) = filter
        && filters.iter().filter(|filter| you(filter)).count() == 1
    {
        let mut others = filters
            .iter()
            .filter(|filter| !you(filter))
            .cloned()
            .collect::<Vec<_>>();
        pool = if others.len() == 1 {
            others.remove(0)
        } else if (object_predicates || exiles) && !others.is_empty() {
            compound = !object_predicates;
            Filter::AllOf(others)
        } else {
            return slot(lowering, part, "casting movement controller");
        };
        &pool
    } else {
        return slot(lowering, part, "casting movement controller");
    };
    let predicate = sacrifice_predicate(lowering, filter)?;
    let matched_exile = exiles && matches!(predicate, TargetSpecPredicate::ObjectMatching { .. });
    if compound && !matched_exile {
        return slot(lowering, part, "casting movement controller");
    }
    if let ir::MovementDestination::OwnersHand(arrival) = destination {
        if !arrival.states.is_empty() || !arrival.counters.is_empty() {
            return slot(lowering, part, "casting movement arrival");
        }
        let predicate = if matches!(filter, Filter::Any) {
            TargetSpecPredicate::Permanent
        } else if let TargetSpecPredicate::PermanentTypes(_)
        | TargetSpecPredicate::PermanentTypeColors { .. }
        | TargetSpecPredicate::PermanentSubtype(_) = predicate
        {
            predicate
        } else if object_predicates
            && matches!(
                predicate,
                TargetSpecPredicate::ObjectMatching { .. }
                    | TargetSpecPredicate::PermanentCharacteristics { .. }
            )
        {
            predicate
        } else {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Engine("a return cost by a quality that no payment reads here"),
            ));
        };
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::ReturnPermanentsToHand {
                predicate,
                count: NumberExpr::Constant(i64::from(count)),
            },
        ));
    }
    if let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
        && arrival.states.is_empty()
        && arrival.counters.is_empty()
        && count == 1
    {
        // The payment asks the controller of a permanent that a predicate
        // describes (rule 602.2).
        if matches!(predicate, TargetSpecPredicate::ObjectMatching { .. }) {
            return Ok(AdditionalCostSpec::Exile(predicate));
        }
        if let TargetSpecPredicate::PermanentTypes(types) = predicate {
            return Ok(AdditionalCostSpec::Exile(
                TargetSpecPredicate::SourceControllerPermanentTypes(types),
            ));
        }
    }
    slot(lowering, part, "casting movement destination")
}

/// Activated movement payments share the fixed controlled-permanent and
/// graveyard payment contracts. The caller owns any paid-object binding.
pub(super) fn activation_move(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Lowered<AdditionalCostSpec> {
    if let Some(payment) = exile_graveyard_card(selections, destination) {
        return Ok(payment);
    }
    // This payment contract supports only face-up exile of one controlled
    // permanent; casting_move checks the full selection and destination.
    if matches!(destination, ir::MovementDestination::Exile { .. }) {
        return casting_move(lowering, part, selections, destination);
    }
    if let ir::MovementDestination::OwnersHand(arrival) = destination {
        if let [
            ir::CostObjectSelection {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            },
        ] = selections
        {
            if !arrival.states.is_empty() || !arrival.counters.is_empty() {
                return slot(lowering, part, "casting movement arrival");
            }
            return return_source(lowering, part);
        }
        return controlled_move(lowering, part, selections, destination, true);
    }
    if matches!(destination, ir::MovementDestination::Library { .. }) {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a cost part that puts cards into a library"),
        ));
    }
    slot(lowering, part, "activation movement destination")
}

/// "Return this permanent to its owner's hand": the counted return payment
/// over the one permanent that is the source. The stack ability keeps the
/// source's last known information (113.7a).
fn return_source(lowering: &mut Lowering, part: &ir::CostPart) -> Lowered<AdditionalCostSpec> {
    if lowering
        .zones
        .as_deref()
        .is_some_and(|zones| zones != [crate::AbilityZone::Battlefield])
    {
        return slot(lowering, part, "returned source zone");
    }
    Ok(AdditionalCostSpec::Extension(
        AdditionalCostExtension::ReturnPermanentsToHand {
            predicate: returned_source(),
            count: NumberExpr::Constant(1),
        },
    ))
}

fn returned_source() -> TargetSpecPredicate {
    TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Permanent,
        predicate: vizier_rules::ObjectPredicate::SameObject(0),
        inputs: vec![TargetSpecPredicateInput::Source],
    }
}

/// Whether a cost returns the ability's own source.
#[cfg(test)]
pub(super) fn returns_source(cost: &AdditionalCostSpec) -> bool {
    matches!(cost, AdditionalCostSpec::Extension(
        AdditionalCostExtension::ReturnPermanentsToHand { predicate, .. }
    ) if *predicate == returned_source())
}

/// A single sacrifice decision can gate the effect on either payment
/// or decline (118.12a). Targets and damage shares are already announced.
pub(super) fn optional_sacrifice(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    objects: &ir::ObjectSet,
    choose: &ir::Count,
    outcome: crate::ResolutionSacrificeOutcome,
) -> Lowered<crate::ResolutionSacrificeSpec> {
    let cost = lower_sacrifice(lowering, part, objects, Some(choose))?;
    let (predicate, exclude_source) = if let AdditionalCostSpec::Sacrifice(predicate) = cost {
        (predicate, false)
    } else if let AdditionalCostSpec::Extension(
        AdditionalCostExtension::SacrificeAnotherPermanent(predicate),
    ) = cost
    {
        (predicate, true)
    } else {
        return slot(lowering, part, "single sacrifice payment");
    };
    if !matches!(
        predicate,
        TargetSpecPredicate::PermanentTypes(_)
            | TargetSpecPredicate::PermanentSubtype(_)
            | TargetSpecPredicate::PermanentCharacteristics { .. }
    ) && !matches!(&predicate, TargetSpecPredicate::ObjectMatching { inputs, .. } if inputs.is_empty())
        && predicate != controlled_permanent()
    {
        // `resolution_sacrifice_attached::candidate_matches` reads no input
        // beside the ability's controller.
        return slot(lowering, part, "single sacrifice predicate");
    }
    Ok(crate::ResolutionSacrificeSpec {
        unless_opponent_counters: None,
        predicate,
        controller: crate::TriggerPlayer::AbilityController,
        chooser: crate::ResolutionSacrificeChooser::Controller,
        exclude_source,
        source_only: false,
        minimum: 0,
        effect_on: outcome,
    })
}

/// Return a fixed number of matching permanents as an optional payment
/// (CR 118.12). The existing object-group choice routes each selected
/// permanent to its owner's hand independently of the payer.
pub(super) fn resolution_return(part: &ir::CostPart) -> Option<crate::ResolutionPaymentCostSpec> {
    use ir::ObjectFilter as Filter;
    let ir::CostPart::Move {
        selections,
        destination: ir::MovementDestination::OwnersHand(arrival),
    } = part
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|n| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(n))?;
    let parts = if let Filter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut selection = crate::ability_spec::ResolutionPermanentSelectionSpec {
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        color: None,
        tapped: None,
        excluded_keywords: Vec::new(),
        controller: None,
        creator: None,
        object: None,
    };
    for atom in parts {
        match atom {
            Filter::CardType(ty) if selection.permanent_types.is_empty() => {
                selection
                    .permanent_types
                    .push(vocabulary::permanent_type(ty)?);
            }
            Filter::Subtype(subtype) if selection.required_subtypes.is_empty() => {
                selection
                    .required_subtypes
                    .push(vocabulary::basic_land_type_name(subtype)?.to_owned());
            }
            Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                if selection.controller.is_none() =>
            {
                selection.controller = Some(crate::TriggerPlayer::AbilityController);
            }
            Filter::Not(excluded)
                if matches!(excluded.as_ref(), Filter::Tapped) && selection.tapped.is_none() =>
            {
                selection.tapped = Some(false);
            }
            Filter::ExiledWith(_)
            | Filter::Primitive { .. }
            | Filter::Condition(_)
            | Filter::Cast { .. }
            | Filter::EnteredFrom(_)
            | Filter::HasKeywordFamily(_)
            | Filter::TargetsAny(_)
            | Filter::OnStack(_)
            | Filter::AbilityOf(_)
            | Filter::HasActivatedAbility(_)
            | Filter::InSet(_)
            | Filter::Name(_)
            | Filter::InZone(_)
            | Filter::BlockedByObject(_)
            | Filter::AttackingDefender(_)
            | Filter::Chosen(_)
            | Filter::IsCard
            | Filter::Any
            | Filter::AllOf(_)
            | Filter::AnyOf(_)
            | Filter::Not(_)
            | Filter::CardType(_)
            | Filter::Supertype(_)
            | Filter::Subtype(_)
            | Filter::Color(_)
            | Filter::Colorless
            | Filter::HasKeyword(_)
            | Filter::ControlledBy(_)
            | Filter::OwnedBy(_)
            | Filter::SameObject(_)
            | Filter::SharesNameWith(_)
            | Filter::Property { .. }
            | Filter::Counters { .. }
            | Filter::Token
            | Filter::Tapped
            | Filter::Attacking
            | Filter::Blocking
            | Filter::Modified
            | Filter::DamagedBy(_)
            | Filter::Shares { .. }
            | Filter::SharesNameWithAny(_)
            | Filter::SharesNameWithAnother(_)
            | Filter::DealtExcessBy(_)
            | Filter::ArrivedThisTurn { .. }
            | Filter::MadeBy(_)
            | Filter::SharesWithAny { .. }
            | Filter::SharesWithEach { .. }
            | Filter::WasAttachedTo(_)
            | Filter::State(_)
            | Filter::AttachedTo(_)
            | Filter::BlockingObject(_)
            | Filter::NthCast { .. }
            | Filter::KickedWith(_)
            | Filter::HasAttached(_)
            | Filter::AttachedToPlayer(_)
            | Filter::Extreme { .. }
            | Filter::ManaSpentFrom(_)
            | Filter::SharesColorWith(_)
            | Filter::ChosenFilter
            | Filter::SharesColorWithAny(_)
            | Filter::History { .. }
            | Filter::ManaSpent { .. }
            | Filter::AlternateCostPaid(_)
            | Filter::ManaCostIs(_)
            | Filter::ManaSymbolInCost(_)
            | Filter::BlockingAny(_)
            | Filter::BlockedByAny(_)
            | Filter::PairedWith(_)
            | Filter::BandedWith(_)
            | Filter::AttachedCount { .. }
            | Filter::ProtectedBy(_)
            | Filter::NameFirstPrintedIn(_)
            | Filter::InStartingDeck(_)
            | Filter::CanTargetOnly(_)
            | Filter::WouldDestroy(_)
            | Filter::TargetableBy(_)
            | Filter::CouldEnchant(_)
            | Filter::CouldProduce(_)
            | Filter::CouldProduceManaOf(_)
            | Filter::ExiledBy { .. }
            | Filter::Noted(_)
            | Filter::ChosenBy { .. }
            | Filter::ChosenOn { .. }
            | Filter::DraftNoted(_)
            | Filter::InPile(_)
            | Filter::InSector(_)
            | Filter::NthChosen(_)
            | Filter::AttackingSame(_)
            | Filter::CastFromAmong(_)
            | Filter::SharesTypeFrom { .. }
            | Filter::SameCard(_)
            | Filter::SharesMostCommonColor(_)
            | Filter::TargetCount(..)
            | Filter::MostCommonCreatureTypeIn(_)
            | Filter::SharesColorWithMana(_)
            | Filter::ManaCostPayableWith(_)
            | Filter::TargetedBy(_)
            | Filter::ColorOutsideCommanderIdentity(_)
            | Filter::CouldBeEnchantedBy(_)
            | Filter::CreatedWith(_)
            | Filter::AssimilatedWith(_)
            | Filter::CommanderOf(_)
            | Filter::NameMatches(_)
            | Filter::RepresentsCharacter(_)
            | Filter::PrintingHas(_)
            | Filter::CastPaymentParticipant { .. }
            | Filter::HasUnsharedCreatureTypeFrom { .. }
            | Filter::RepresentsAnimal(_)
            | Filter::RepresentsCharacterTrait(_)
            | Filter::NameFromChoice(_)
            | Filter::IllustratedByChoice(_)
            | Filter::SharesPlaneAffiliationColor { .. }
            | Filter::HasReminderText
            | Filter::MatchesAnyCreatureType { .. }
            | Filter::ControlledContinuouslySince { .. }
            | Filter::HasDefinedCharacteristics
            | Filter::HasBasicLandType => return None,
        }
    }
    if selection.permanent_types.len() + selection.required_subtypes.len() != 1 {
        return None;
    }
    Some(crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        destination: crate::AbilityZone::Hand,
        selection,
        mandatory: false,
        quantity_variable: 0,
        minimum: count,
        maximum: count,
        exact_source_counter: None,
    })
}

/// The same quantity rules apply when the controller is offered a sacrifice
/// as a trigger resolves (118.12, 701.21a). One card type or subtype is a
/// typed field of the selection. Any other filter, "another" included, is
/// the shared object predicate, tested against the permanents at that time
/// (608.2d).
pub(super) fn resolution_sacrifice(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    objects: &ir::ObjectSet,
    choose: Option<&ir::Count>,
) -> Lowered<crate::ResolutionPaymentCostSpec> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects
    else {
        return unpooled_sacrifice(lowering, part, objects);
    };
    let count = match choose {
        Some(ir::Count::Exactly(ir::Expr::Constant(count))) => {
            u16::try_from(*count).ok().filter(|count| *count > 0)
        }
        Some(
            ir::Count::UpTo(_)
            | ir::Count::AnyNumber
            | ir::Count::All
            | ir::Count::AtLeast(..)
            | ir::Count::AsManyAsCan(..)
            | ir::Count::PerPlayer { .. }
            | ir::Count::Between { .. }
            | ir::Count::Exactly(_),
        )
        | None => None,
    };
    let Some(count) = count else {
        // `ResolutionSacrificeDefinition` has a least number and no greatest.
        let gap = if matches!(choose, Some(ir::Count::UpTo(_))) {
            NodeCapability::Engine("a resolution sacrifice of up to a number of permanents")
        } else {
            NodeCapability::Slot("sacrifice count")
        };
        return Err(lowering.refuse("CostPart", part, gap));
    };
    if count > vizier_rules::MAXIMUM_BOUNDED_ITEMS {
        return slot(lowering, part, "sacrifice count at resolution");
    }
    let mut selection = crate::ability_spec::ResolutionPermanentSelectionSpec {
        permanent_types: Vec::new(),
        required_subtypes: Vec::new(),
        color: None,
        tapped: None,
        excluded_keywords: Vec::new(),
        controller: Some(crate::TriggerPlayer::AbilityController),
        creator: None,
        object: None,
    };
    let typed = if let ir::ObjectFilter::CardType(kind) = filter {
        vocabulary::permanent_type(kind)
    } else {
        None
    };
    if let Some(kind) = typed {
        selection.permanent_types.push(kind);
    } else if let ir::ObjectFilter::Subtype(kind) = filter {
        selection
            .required_subtypes
            .push(permanent_subtype(lowering, kind)?.to_owned());
    } else if !matches!(filter, ir::ObjectFilter::Any) {
        selection.object = Some(selection_predicate(lowering, filter)?);
    }
    Ok(crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        destination: crate::AbilityZone::Graveyard,
        selection,
        mandatory: false,
        quantity_variable: 0,
        minimum: count,
        maximum: count,
        exact_source_counter: None,
    })
}

/// The shared predicate of a resolution selection. It reads the source, the
/// controller, subtypes and card names. A value that the body computes is
/// refused.
fn selection_predicate(
    lowering: &mut Lowering,
    pool: &ir::ObjectFilter,
) -> Lowered<crate::ability_spec::SelectionPredicateSpec> {
    let lowered = filter::lower_reading(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            names: true,
            ..filter::Reads::default()
        },
        pool,
    )?;
    if let Some((
        _,
        TargetSpecPredicate::ObjectMatching {
            predicate, inputs, ..
        },
    )) = super::targets::matching(vizier_content_magic::TargetObjectDomain::Permanent, lowered)
    {
        Ok(crate::ability_spec::SelectionPredicateSpec { predicate, inputs })
    } else {
        Err(lowering.refuse(
            "ObjectFilter",
            pool,
            NodeCapability::Slot("sacrifice predicate at resolution"),
        ))
    }
}

/// A filter that excludes the ability's source: "another". The rest of the
/// filter is the pool the player chooses from.
fn split_another(filter: &ir::ObjectFilter) -> (&ir::ObjectFilter, bool) {
    let is_source = |inner: &ir::ObjectFilter| {
        matches!(inner, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
    };
    if let ir::ObjectFilter::AllOf(filters) = filter
        && let [pool, ir::ObjectFilter::Not(excluded)] | [ir::ObjectFilter::Not(excluded), pool] =
            filters.as_slice()
        && is_source(excluded)
    {
        return (pool, true);
    }
    if let ir::ObjectFilter::Not(excluded) = filter
        && is_source(excluded)
    {
        return (&ir::ObjectFilter::Any, true);
    }
    (filter, false)
}

/// "A Goblin token": the token's subtype.
fn token_subtype(lowering: &mut Lowering, filter: &ir::ObjectFilter) -> Lowered<Option<String>> {
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return Ok(None);
    };
    let ([ir::ObjectFilter::Token, ir::ObjectFilter::Subtype(kind)]
    | [ir::ObjectFilter::Subtype(kind), ir::ObjectFilter::Token]) = filters.as_slice()
    else {
        return Ok(None);
    };
    permanent_subtype(lowering, kind).map(|name| Some(name.to_owned()))
}

fn permanent_subtype(lowering: &mut Lowering, kind: &SubType) -> Lowered<&'static str> {
    vocabulary::permanent_subtype_name(kind)
        .ok_or_else(|| lowering.refuse("SubType", kind, vocabulary::unnamed_subtype(kind)))
}

/// The catalog's fixed predicate for a recognized pool,
/// and otherwise the engine's object predicate for the filter. The player
/// controls every permanent they sacrifice, so the predicate need not name
/// a controller.
fn sacrifice_predicate(
    lowering: &mut Lowering,
    pool: &ir::ObjectFilter,
) -> Lowered<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    let fixed = match pool {
        Filter::Any => Some(controlled_permanent()),
        Filter::CardType(kind) => vocabulary::permanent_type(kind)
            .map(|kind| TargetSpecPredicate::PermanentTypes(vec![kind])),
        Filter::AnyOf(filters) if filters.len() > 1 => filters
            .iter()
            .map(|filter| {
                if let Filter::CardType(kind) = filter {
                    vocabulary::permanent_type(kind)
                } else {
                    None
                }
            })
            .collect::<Option<Vec<_>>>()
            .map(TargetSpecPredicate::PermanentTypes)
            // "an artifact or Goblin" keeps a form that the card prints.
            .or_else(|| vocabulary::type_or_subtype_union(pool)),
        Filter::Subtype(kind) => Some(TargetSpecPredicate::PermanentSubtype(
            permanent_subtype(lowering, kind)?.to_owned(),
        )),
        Filter::AllOf(filters) => match filters.as_slice() {
            [first, second, third]
                if nontoken_creature_other_than_source(&[first, second, third]) =>
            {
                let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                    Vec::new(),
                    TargetSpecControllerRelation::Any,
                );
                if let TargetSpecPredicate::PermanentCharacteristics {
                    nontoken,
                    exclude_source,
                    ..
                } = &mut predicate
                {
                    *nontoken = true;
                    *exclude_source = true;
                }
                Some(predicate)
            }
            [Filter::CardType(CardType::Creature), Filter::Not(inner)]
            | [Filter::Not(inner), Filter::CardType(CardType::Creature)]
                if matches!(inner.as_ref(), Filter::Tapped) =>
            {
                Some(TargetSpecPredicate::UntappedCreatureControlledBy(
                    TargetSpecControllerRelation::SourceController,
                ))
            }
            [Filter::CardType(CardType::Creature), Filter::Color(color)]
            | [Filter::Color(color), Filter::CardType(CardType::Creature)] => fixed_color(color)
                .map(|color| TargetSpecPredicate::PermanentTypeColors {
                    card_types: vec![crate::PermanentType::Creature],
                    colors: vec![color],
                }),
            [Filter::CardType(CardType::Creature), Filter::AnyOf(colors)]
            | [Filter::AnyOf(colors), Filter::CardType(CardType::Creature)] => two_colors(colors)
                .map(|colors| TargetSpecPredicate::PermanentTypeColors {
                    card_types: vec![crate::PermanentType::Creature],
                    colors,
                }),
            filters => snow_land(lowering, filters),
        },
        Filter::Not(_)
        | Filter::Supertype(_)
        | Filter::Color(_)
        | Filter::Colorless
        | Filter::HasKeyword(_)
        | Filter::ControlledBy(_)
        | Filter::OwnedBy(_)
        | Filter::Token
        | Filter::Tapped
        | Filter::Attacking
        | Filter::Blocking
        | Filter::AnyOf(_)
        | Filter::ExiledWith(..)
        | Filter::Primitive { .. }
        | Filter::Condition(..)
        | Filter::Cast { .. }
        | Filter::EnteredFrom(..)
        | Filter::HasKeywordFamily(..)
        | Filter::TargetsAny(..)
        | Filter::OnStack(..)
        | Filter::AbilityOf(..)
        | Filter::HasActivatedAbility(..)
        | Filter::InSet(..)
        | Filter::Name(..)
        | Filter::InZone(..)
        | Filter::BlockedByObject(..)
        | Filter::AttackingDefender(..)
        | Filter::Chosen(..)
        | Filter::IsCard
        | Filter::SameObject(..)
        | Filter::SharesNameWith(..)
        | Filter::Property { .. }
        | Filter::Counters { .. }
        | Filter::Modified
        | Filter::DamagedBy(..)
        | Filter::Shares { .. }
        | Filter::SharesNameWithAny(..)
        | Filter::SharesNameWithAnother(..)
        | Filter::DealtExcessBy(..)
        | Filter::ArrivedThisTurn { .. }
        | Filter::MadeBy(..)
        | Filter::SharesWithAny { .. }
        | Filter::SharesWithEach { .. }
        | Filter::WasAttachedTo(..)
        | Filter::State(..)
        | Filter::AttachedTo(..)
        | Filter::BlockingObject(..)
        | Filter::NthCast { .. }
        | Filter::KickedWith(..)
        | Filter::HasAttached(..)
        | Filter::AttachedToPlayer(..)
        | Filter::Extreme { .. }
        | Filter::ManaSpentFrom(..)
        | Filter::SharesColorWith(..)
        | Filter::ChosenFilter
        | Filter::SharesColorWithAny(..)
        | Filter::History { .. }
        | Filter::ManaSpent { .. }
        | Filter::AlternateCostPaid(..)
        | Filter::ManaCostIs(..)
        | Filter::ManaSymbolInCost(..)
        | Filter::BlockingAny(..)
        | Filter::BlockedByAny(..)
        | Filter::PairedWith(..)
        | Filter::BandedWith(..)
        | Filter::AttachedCount { .. }
        | Filter::ProtectedBy(..)
        | Filter::NameFirstPrintedIn(..)
        | Filter::InStartingDeck(..)
        | Filter::CanTargetOnly(..)
        | Filter::WouldDestroy(..)
        | Filter::TargetableBy(..)
        | Filter::CouldEnchant(..)
        | Filter::CouldProduce(..)
        | Filter::CouldProduceManaOf(..)
        | Filter::ExiledBy { .. }
        | Filter::Noted(..)
        | Filter::ChosenBy { .. }
        | Filter::ChosenOn { .. }
        | Filter::DraftNoted(..)
        | Filter::InPile(..)
        | Filter::InSector(..)
        | Filter::NthChosen(..)
        | Filter::AttackingSame(..)
        | Filter::CastFromAmong(..)
        | Filter::SharesTypeFrom { .. }
        | Filter::SameCard(..)
        | Filter::SharesMostCommonColor(..)
        | Filter::TargetCount(..)
        | Filter::MostCommonCreatureTypeIn(..)
        | Filter::SharesColorWithMana(..)
        | Filter::ManaCostPayableWith(..)
        | Filter::TargetedBy(..)
        | Filter::ColorOutsideCommanderIdentity(..)
        | Filter::CouldBeEnchantedBy(..)
        | Filter::CreatedWith(..)
        | Filter::AssimilatedWith(..)
        | Filter::CommanderOf(..)
        | Filter::NameMatches(..)
        | Filter::RepresentsCharacter(..)
        | Filter::PrintingHas(..)
        | Filter::CastPaymentParticipant { .. }
        | Filter::HasUnsharedCreatureTypeFrom { .. }
        | Filter::RepresentsAnimal(..)
        | Filter::RepresentsCharacterTrait(..)
        | Filter::NameFromChoice(..)
        | Filter::IllustratedByChoice(..)
        | Filter::SharesPlaneAffiliationColor { .. }
        | Filter::HasReminderText
        | Filter::MatchesAnyCreatureType { .. }
        | Filter::ControlledContinuouslySince { .. }
        | Filter::HasDefinedCharacteristics
        | Filter::HasBasicLandType => None,
    };
    if let Some(predicate) = fixed {
        return Ok(predicate);
    }
    // A cost can name its source, as "another" does, and the choice that the
    // source made as it entered.
    let reads = filter::Reads {
        source: true,
        names: true,
        ..filter::Reads::default()
    };
    object_predicate(lowering, pool, reads, "sacrifice cost predicate")
}

/// The engine's object predicate for a pool the catalog's fixed forms do not
/// name. It reads the ability's controller, subtypes, the source when `reads`
/// allows it, and card names; a value computed by the body has no place in a
/// cost.
pub(super) fn object_predicate(
    lowering: &mut Lowering,
    pool: &ir::ObjectFilter,
    reads: filter::Reads,
    slot: &'static str,
) -> Lowered<TargetSpecPredicate> {
    let mut scope = Scope::default();
    let lowered = filter::lower_reading(lowering, &mut scope, reads, pool)?;
    let inputs = lowered
        .inputs
        .into_iter()
        .map(|input| match input {
            Input::Controller => Some(TargetSpecPredicateInput::Controller),
            Input::Subtype(subtype) => Some(TargetSpecPredicateInput::Subtype(subtype)),
            Input::Source => Some(TargetSpecPredicateInput::Source),
            Input::Register(_)
            | Input::ChosenX
            | Input::Counted(_)
            | Input::SourceSuccessor
            | Input::EventSuccessor
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::ControllerGraveyardSize
            | Input::EventAmount
            | Input::EventPlayer => None,
        })
        .gather::<Option<Vec<_>>>();
    if let (Some(predicate), Some(inputs)) = (lowered.predicate, inputs) {
        Ok(TargetSpecPredicate::ObjectMatching {
            domain: vizier_content_magic::TargetObjectDomain::Permanent,
            predicate,
            inputs,
        })
    } else {
        Err(lowering.refuse(
            "ObjectFilter",
            pool,
            NodeCapability::Engine(if slot == "sacrifice cost predicate" {
                "a sacrifice predicate that reads a value of the resolution"
            } else {
                "a selection predicate that reads a value of the resolution"
            }),
        ))
    }
}

/// "A permanent": any permanent its controller controls.
pub(crate) fn controlled_permanent() -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: Vec::new(),
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: TargetSpecControllerRelation::SourceController,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

/// Tap a single controlled creature other than the source (CR 702.184a).
pub(crate) fn tap_another_creature() -> AdditionalCostSpec {
    let mut predicate = controlled_permanent();
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        exclude_source,
        ..
    } = &mut predicate
    else {
        unreachable!("controlled permanent characteristics")
    };
    required_types.push(crate::PermanentType::Creature);
    *exclude_source = true;
    AdditionalCostSpec::Exhaust(predicate)
}

/// "Another nontoken creature".
fn nontoken_creature_other_than_source(filters: &[&ir::ObjectFilter; 3]) -> bool {
    use ir::ObjectFilter as Filter;
    filters
        .iter()
        .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Token)))
        && filters.iter().any(|filter| {
            matches!(filter, Filter::Not(inner)
                if matches!(inner.as_ref(), Filter::SameObject(ir::ObjectRef::Source)))
        })
}

/// "A snow land" or "a snow Forest" the player controls.
fn snow_land(lowering: &mut Lowering, filters: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{CardType as Type, Subtype, Supertype};
    use oracle_ir_grammar::model::mtg_types::SuperType::Snow;
    let land_type = match filters {
        [Supertype(Snow), land] | [land, Supertype(Snow)] => {
            if matches!(land, Type(CardType::Land)) {
                None
            } else if let Subtype(kind) = land {
                Some(crate::compiler_clause_parts::basic_land_subtype(
                    permanent_subtype(lowering, kind).ok()?,
                )?)
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(crate::compiler_snow_predicate::controlled_snow_land(
        land_type,
    ))
}

/// A color word other than colorless.
fn fixed_color(color: &ir::ManaColor) -> Option<crate::ManaColor> {
    vocabulary::fixed_color(color).filter(|color| *color != crate::ManaColor::Colorless)
}

/// "A black or red creature": two different colors, in catalog order.
fn two_colors(colors: &[ir::ObjectFilter]) -> Option<Vec<crate::ManaColor>> {
    if colors.len() != 2 {
        return None;
    }
    vocabulary::color_alternatives(colors).filter(|colors| colors.len() == 2)
}

/// "Discard a card", "Discard two land cards", "Discard a red card" or
/// "Discard a card at random": the player discards as the cost is paid
/// (rule 701.9a); at random, the card is chosen by the game (rule 701.9b).
pub fn lower_discard(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    count: &ir::Expr,
    filter: &ir::ObjectFilter,
    random: bool,
) -> Lowered<AdditionalCostSpec> {
    use ir::ObjectFilter as Filter;
    let ir::Expr::Constant(count) = count else {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a discard cost of a computed number of cards"),
        ));
    };
    let Some(count) = u16::try_from(*count).ok().filter(|count| *count > 0) else {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a discard cost of a computed number of cards"),
        ));
    };
    if count == 1
        && !random
        && let Some(rest) = super::cost_mana_value::split(filter)
    {
        return super::cost_mana_value::discard(lowering, &rest);
    }
    let extension = match (filter, random) {
        (Filter::Any, true) => AdditionalCostExtension::DiscardRandomCards(count),
        (Filter::Any, false) if count == 1 => AdditionalCostExtension::DiscardChosenCard,
        (Filter::CardType(kind), false) => AdditionalCostExtension::DiscardPermanentsOfType {
            count,
            permanent_type: match vocabulary::permanent_type(kind) {
                Some(permanent_type) => permanent_type,
                None => return slot(lowering, part, "discarded card type"),
            },
        },
        (Filter::Color(color), false) if count == 1 => AdditionalCostExtension::DiscardCard {
            color: match fixed_color(color) {
                Some(color) => color,
                None => return slot(lowering, part, "discarded card color"),
            },
            nonmatching: false,
        },
        (Filter::Not(inner), false) if count == 1 && matches!(inner.as_ref(), Filter::Color(_)) => {
            let Filter::Color(color) = inner.as_ref() else {
                return slot(lowering, part, "discarded card color");
            };
            AdditionalCostExtension::DiscardCard {
                color: match fixed_color(color) {
                    Some(color) => color,
                    None => return slot(lowering, part, "discarded card color"),
                },
                nonmatching: true,
            }
        }
        (
            Filter::SameObject(ir::ObjectRef::Earlier {
                what: ir::EarlierObjects::LastDrawn,
                by: None,
            }),
            false,
        ) if count == 1 => AdditionalCostExtension::DiscardLastCardDrawnThisTurn,
        (_, false) => AdditionalCostExtension::DiscardMatching {
            count,
            object: hand_card_predicate(lowering, filter)?,
        },
        (_, true) => return slot(lowering, part, "filtered random discard"),
    };
    Ok(AdditionalCostSpec::Extension(extension))
}

/// The engine's object predicate over one card in the payer's hand: a name,
/// types, supertypes, subtypes and colours. "Another" excludes the source.
pub(super) fn hand_card_predicate(
    lowering: &mut Lowering,
    pool: &ir::ObjectFilter,
) -> Lowered<crate::ability_spec::SelectionPredicateSpec> {
    let reads = filter::Reads {
        source: true,
        names: true,
        ..filter::Reads::default()
    };
    let TargetSpecPredicate::ObjectMatching {
        predicate, inputs, ..
    } = object_predicate(lowering, pool, reads, "discard filter")?
    else {
        return Err(lowering.refuse("ObjectFilter", pool, NodeCapability::Slot("discard filter")));
    };
    Ok(crate::ability_spec::SelectionPredicateSpec { predicate, inputs })
}

/// A resolution payment states one counter kind, so the payer cannot choose
/// it (`ResolutionPaymentCost::SourceCounters`).
const ANY_COUNTER_KIND: NodeCapability =
    NodeCapability::Engine("a counter removal of a kind the payer chooses");

/// A granted ability holds no reference to the permanent that granted it, so
/// payment cannot find the object (`sacrifice_cost_object_matches`).
const GRANTER: NodeCapability =
    NodeCapability::Engine("a cost that names the object that granted the ability");

/// The most times that one count is added to itself for "N for each".
const MAXIMUM_COUNT_FACTOR: i64 = 20;

/// A cost amount that the game gives as the cost is determined (rule
/// 601.2f): the cards in the payer's hand, the counters on the source, and a
/// number of them for each. `None` for another amount.
fn game_count(amount: &ir::Expr) -> Option<NumberExpr> {
    if let ir::Expr::CountObjects(objects) = amount
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Hand,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            }
        )
    {
        Some(NumberExpr::Extension(NumberQuery::ControllerHandCardCount))
    } else if let ir::Expr::CountCounters {
        information: ir::Information::CurrentOrLastKnown,
        recipients,
        kind: Some(kind),
    } = amount
        && matches!(
            recipients.as_ref(),
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
    {
        vocabulary::resolved_counter(kind)
            .map(|kind| NumberExpr::Extension(NumberQuery::SourceCounterCount(kind)))
    } else if let ir::Expr::Multiply(factor, each) = amount
        && let ir::Expr::Constant(factor) = factor.as_ref()
        && (1..=MAXIMUM_COUNT_FACTOR).contains(factor)
    {
        let each = game_count(each)?;
        Some((1..*factor).fold(each.clone(), |sum, _| {
            NumberExpr::Add(Box::new(sum), Box::new(each.clone()))
        }))
    } else {
        None
    }
}

/// "Pay 2 life": the player loses that much life as the cost is paid, and
/// cannot pay more life than they have (rule 119.4).
pub fn lower_life(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    amount: &ir::Expr,
) -> Lowered<AdditionalCostSpec> {
    if let ir::Expr::Constant(amount) = amount
        && *amount > 0
    {
        Ok(AdditionalCostSpec::PayLife(NumberExpr::Constant(*amount)))
    } else if matches!(amount, ir::Expr::Constant(_) | ir::Expr::AnnouncedX) {
        slot(lowering, part, "life cost amount")
    } else if matches!(
        amount,
        ir::Expr::PlayerNumber {
            player: ir::PlayerRef::AbilityController,
            number: ir::PlayerNumber::CommanderColorIdentity,
        }
    ) {
        Ok(AdditionalCostSpec::PayLife(NumberExpr::Extension(
            NumberQuery::ControllerCommanderColorCount,
        )))
    } else if let Some(amount) = game_count(amount) {
        Ok(AdditionalCostSpec::PayLife(amount))
    } else {
        Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a cost amount that reads the game state"),
        ))
    }
}

/// "Remove a +1/+1 counter from this creature": the source loses that many
/// counters of the kind as the cost is paid (rule 118.3: it must have them).
pub fn lower_counters(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    removals: &[ir::CounterRemoval],
) -> Lowered<SourceCounterCostSpec> {
    let [removal] = removals else {
        return slot(lowering, part, "several counter removals");
    };
    let ir::CounterRemoval {
        player,
        recipients,
        kind,
        amount,
        selection,
    } = removal;
    let from_source = matches!(
        recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    );
    if !matches!(player, ir::PlayerRef::AbilityController) {
        return slot(lowering, part, "counter removal choice");
    }
    // An activation takes chosen counters in `chosen_removal`. A resolution
    // payment has `ResolutionPaymentCost::SourceCounters` only.
    if selection.is_some() || !from_source {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a resolution payment of counters from a chosen object"),
        ));
    }
    let Some(kind) = kind else {
        return Err(lowering.refuse("CostPart", part, ANY_COUNTER_KIND));
    };
    let ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(count))) = amount else {
        return Err(lowering.refuse("CostPart", part, source_amount_gap(amount)));
    };
    let Some(count) = u32::try_from(*count).ok().filter(|count| *count > 0) else {
        return slot(lowering, part, "counter removal amount");
    };
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    Ok(SourceCounterCostSpec { counter, count })
}

/// What a removal from the source still needs for an amount that is not one
/// constant. `additional_cost_source_counters::plan` reads the amount from the
/// announced choices only, and `chosen_x_additional_cost_range` offers X from
/// zero.
fn source_amount_gap(amount: &ir::CounterAmount) -> NodeCapability {
    match amount {
        ir::CounterAmount::All => NodeCapability::Engine("a counter removal of every counter"),
        ir::CounterAmount::Count(ir::Count::AtLeast(_)) => {
            NodeCapability::Engine("a counter removal with a least number the payer may exceed")
        }
        ir::CounterAmount::Count(
            ir::Count::Exactly(ir::Expr::AnnouncedX | ir::Expr::Constant(_))
            | ir::Count::UpTo(_)
            | ir::Count::AnyNumber
            | ir::Count::All
            | ir::Count::AsManyAsCan(_)
            | ir::Count::PerPlayer { .. }
            | ir::Count::Between { .. },
        )
        | ir::CounterAmount::AmongThem(_) => {
            NodeCapability::Engine("a counter removal amount that the payer divides or bounds")
        }
        ir::CounterAmount::Count(ir::Count::Exactly(_)) => {
            NodeCapability::Engine("a counter removal count that the game fixes")
        }
    }
}

/// Whether a removal takes its counters from something other than the source.
pub(super) fn removes_from_chosen(removals: &[ir::CounterRemoval]) -> bool {
    matches!(removals, [removal] if !matches!(
        removal.recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ))
}

/// Whether a removal takes counters of no stated kind from the source.
pub(super) fn any_kind_from_source(removals: &[ir::CounterRemoval]) -> bool {
    matches!(removals, [ir::CounterRemoval { kind: None, .. }]) && !removes_from_chosen(removals)
}

/// "Remove two counters from this creature": the payer names the kind of each
/// counter as the cost is paid (rule 601.2h).
pub(super) fn source_any_removal(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    removals: &[ir::CounterRemoval],
) -> Lowered<AdditionalCostSpec> {
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: _,
            kind: None,
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(count))),
            selection: None,
        },
    ] = removals
    else {
        return slot(lowering, part, "counter removal amount");
    };
    let Some(count) = u16::try_from(*count).ok().filter(|count| *count > 0) else {
        return slot(lowering, part, "counter removal amount");
    };
    let reads = filter::Reads {
        source: true,
        ..filter::Reads::default()
    };
    let source = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
    let predicate = object_predicate(lowering, &source, reads, "counter removal predicate")?;
    Ok(AdditionalCostSpec::Extension(
        AdditionalCostExtension::RemoveAnyCounters { predicate, count },
    ))
}

/// "Remove a +1/+1 counter from a creature you control" and "remove two +1/+1
/// counters from among artifacts you control": the payer chooses the
/// permanents as the cost is paid (rule 601.2h), one choice for each counter.
/// A removal that states no kind also lets the payer name the kinds.
pub(super) fn chosen_removal(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    removals: &[ir::CounterRemoval],
) -> Lowered<AdditionalCostSpec> {
    use ir::ObjectFilter as Filter;
    let [
        ir::CounterRemoval {
            player,
            recipients,
            kind,
            amount,
            selection,
        },
    ] = removals
    else {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("several counter removals in one cost part"),
        ));
    };
    if !matches!(player, ir::PlayerRef::AbilityController) {
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a counter removal that another player pays"),
        ));
    }
    let ir::Recipients::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    }) = recipients
    else {
        if matches!(
            recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::GrantingObject))
        ) {
            return Err(lowering.refuse("CostPart", part, GRANTER));
        }
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a counter removal from an object that no payment names"),
        ));
    };
    // "From a creature" takes every counter from one choice. "From among"
    // spreads them, which the one-choice-per-counter payment states exactly.
    let count = match (selection, amount) {
        (
            Some(ir::SelectionChoice {
                player: ir::PlayerRef::AbilityController,
                count: ir::Count::Exactly(ir::Expr::Constant(1)),
            }),
            ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(count))),
        ) => {
            if *count != 1 {
                return Err(lowering.refuse(
                    "CostPart",
                    part,
                    NodeCapability::Engine("several counters from one chosen permanent"),
                ));
            }
            1
        }
        (None, ir::CounterAmount::AmongThem(ir::Count::Exactly(ir::Expr::Constant(count)))) => {
            *count
        }
        _ => {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Engine("a counter removal amount that the payer divides or bounds"),
            ));
        }
    };
    let Some(count) = u16::try_from(count).ok().filter(|count| *count > 0) else {
        return slot(lowering, part, "counter removal amount");
    };
    // The payment takes counters only from permanents its payer controls.
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    if !(controlled(filter)
        || matches!(filter, Filter::AllOf(filters) if filters.iter().any(controlled)))
    {
        return slot(
            lowering,
            part,
            "counter removal from another player's permanent",
        );
    }
    let reads = filter::Reads {
        source: true,
        names: true,
        ..filter::Reads::default()
    };
    let predicate = object_predicate(lowering, filter, reads, "counter removal predicate")?;
    let Some(kind) = kind else {
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::RemoveAnyCounters { predicate, count },
        ));
    };
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    Ok(AdditionalCostSpec::Extension(
        AdditionalCostExtension::RemoveCountersExact {
            predicate,
            counter,
            count,
        },
    ))
}

/// A distributed counter payment keeps its selection and minimum in the
/// activation cost. The consuming program must bind its payment receipt.
pub(super) fn distributed_removal(
    lowering: &mut Lowering,
    removals: &[ir::CounterRemoval],
) -> Option<AdditionalCostSpec> {
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: ir::ObjectFilter::AllOf(filters),
                }),
            kind: Some(counter),
            amount: ir::CounterAmount::AmongThem(ir::Count::AtLeast(ir::Expr::Constant(1))),
            selection: None,
        },
    ] = removals
    else {
        return None;
    };
    let kind = match filters.as_slice() {
        [
            ir::ObjectFilter::CardType(kind),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]
        | [
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            ir::ObjectFilter::CardType(kind),
        ] => vocabulary::permanent_type(kind)?,
        _ => return None,
    };
    Some(AdditionalCostSpec::RemoveCounters {
        selection: TargetSpecPredicate::SourceControllerPermanentTypes(vec![kind]),
        counter: vocabulary::counter_kind(lowering, counter).ok()?,
        minimum: 1,
    })
}

/// A variable number of counters paid from the activating permanent.
/// Retain the cost component so a later read cannot observe another payment.
pub(crate) fn variable_removal(cost: &ir::Cost) -> Option<(&oracle_ir::counter::CounterKind, u32)> {
    let [
        ir::CostPart::TapSymbol,
        ir::CostPart::RemoveCounters { removals },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(counter),
            // "Any number of" counters, and "X" counters.
            amount:
                ir::CounterAmount::Count(
                    ir::Count::AnyNumber | ir::Count::Exactly(ir::Expr::AnnouncedX),
                ),
            selection: None,
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    Some((counter, 1))
}

/// A payment that taps an untapped permanent is separate from the
/// source's tap symbol (rule 107.5). The paying player chooses from the
/// untapped permanents they control. Counted untaps reverse the state
/// requirement. An activation admits them beside an untap symbol (rule 107.6)
/// or on a source that is no creature.
///
/// A tap pool that no fixed field states is the engine's object predicate.
/// Payment tests it once for each permanent on the battlefield.
pub(super) fn tap_cost(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    selections: &[ir::CostObjectSelection],
    tapped: bool,
) -> Lowered<AdditionalCostSpec> {
    if let Some(payment) = fixed_tap_cost(selections, tapped) {
        return Ok(payment);
    }
    // Only a tap reads the shared predicate. An untap keeps its fixed pools.
    if !tapped {
        // `additional_cost_untap::eligible` admits the payer's permanents.
        let others = |filter: &ir::ObjectFilter| {
            matches!(
                filter,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(_))
            )
        };
        let opponents = selections.iter().any(|selection| {
            selection
                .objects
                .battlefield_filter()
                .is_some_and(|filter| {
                    others(filter)
                        || matches!(filter, ir::ObjectFilter::AllOf(filters)
                        if filters.iter().any(others))
                })
        });
        if opponents {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Engine("an untap of a permanent that another player controls"),
            ));
        }
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("an untap cost of a pool that no fixed payment states"),
        ));
    }
    if let [selection] = selections {
        if matches!(
            selection.objects,
            ir::ObjectSet::One(ir::ObjectRef::GrantingObject)
        ) {
            return Err(lowering.refuse("CostPart", part, GRANTER));
        }
        if !matches!(
            selection.choose,
            None | Some(ir::Count::Exactly(ir::Expr::Constant(_)))
        ) {
            return Err(lowering.refuse(
                "CostPart",
                part,
                NodeCapability::Engine("a tap count that X or the payer fixes"),
            ));
        }
    }
    let (count, qualifiers) = match tap_selection(selections, tapped) {
        Ok(selection) => selection,
        Err(missing) => return slot(lowering, part, missing),
    };
    let predicate = if qualifiers.is_empty() {
        controlled_permanent()
    } else {
        let pool = ir::ObjectFilter::AllOf(qualifiers.into_iter().cloned().gather());
        // "Another" reads the source's identity (201.5).
        let reads = filter::Reads {
            source: true,
            names: true,
            ..filter::Reads::default()
        };
        object_predicate(lowering, &pool, reads, "tap cost predicate")?
    };
    Ok(if count == 1 {
        AdditionalCostSpec::Exhaust(predicate)
    } else {
        AdditionalCostSpec::Extension(AdditionalCostExtension::TapPermanentCount {
            count,
            predicate,
        })
    })
}

/// The exact count of permanents on the battlefield that the payer controls
/// and whose tap state the cost changes, with the filter's other qualifiers.
/// The error names the operand that the payment cannot state.
fn tap_selection(
    selections: &[ir::CostObjectSelection],
    tapped: bool,
) -> Result<(u16, Vec<&ir::ObjectFilter>), &'static str> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let [
        ir::CostObjectSelection {
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: Filter::AllOf(filters),
                },
            choose,
        },
    ] = selections
    else {
        return Err("tap cost selection");
    };
    let Some(ir::Count::Exactly(ir::Expr::Constant(count))) = choose else {
        return Err("tap cost count");
    };
    let count = u16::try_from(*count)
        .ok()
        .filter(|count| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(count))
        .ok_or("tap cost count")?;
    let mut controller = false;
    let mut state = false;
    let mut qualifiers = Vec::new();
    for filter in filters {
        if matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        ) {
            if std::mem::replace(&mut controller, true) {
                return Err("tap cost controller");
            }
        } else if (tapped
            && matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Tapped)))
            || (!tapped && matches!(filter, Filter::Tapped))
        {
            if std::mem::replace(&mut state, true) {
                return Err("tap cost state");
            }
        } else {
            qualifiers.push(filter);
        }
    }
    if !controller {
        return Err("tap cost controller");
    }
    if !state {
        return Err("tap cost state");
    }
    Ok((count, qualifiers))
}

/// The pools that the catalog's fixed tap and untap fields already state.
/// These forms keep their encoding and hash.
fn fixed_tap_cost(
    selections: &[ir::CostObjectSelection],
    tapped: bool,
) -> Option<AdditionalCostSpec> {
    use ir::ObjectFilter as Filter;
    if tapped
        && let [
            ir::CostObjectSelection {
                choose: None,
                objects: ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source)),
            },
        ] = selections
        && matches!(source.as_ref(), ir::ObjectRef::Source)
    {
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::TapAttachedPermanent,
        ));
    }
    let (count, qualifiers) = tap_selection(selections, tapped).ok()?;
    if tapped
        && count == 1
        && let Some(predicate) = single_tap(&qualifiers)
    {
        return Some(AdditionalCostSpec::Exhaust(predicate));
    }
    // A counted payment uses the same controlled-object predicates as
    // the single-object cost; only literal artifact and subtype shapes
    // are added here. Keep untap and other qualifiers on their old path.
    if tapped
        && count > 1
        && matches!(
            qualifiers.as_slice(),
            [Filter::CardType(CardType::Artifact) | Filter::Subtype(_)]
        )
    {
        let predicate = single_tap(&qualifiers)?;
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::TapPermanentCount { count, predicate },
        ));
    }
    let color = match qualifiers.as_slice() {
        [Filter::CardType(CardType::Creature)] => None,
        [Filter::CardType(CardType::Creature), Filter::Color(color)]
        | [Filter::Color(color), Filter::CardType(CardType::Creature)] => Some(
            vocabulary::fixed_color(color).filter(|value| *value != crate::ManaColor::Colorless)?,
        ),
        _ => return None,
    };
    let mut predicate = controlled_permanent();
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        required_colors,
        ..
    } = &mut predicate
    else {
        return None;
    };
    required_types.push(crate::PermanentType::Creature);
    required_colors.extend(color);
    Some(AdditionalCostSpec::Extension(if tapped {
        AdditionalCostExtension::TapPermanentCount { count, predicate }
    } else {
        AdditionalCostExtension::UntapPermanentCount { count, predicate }
    }))
}

/// The catalog predicate for tapping one permanent as a cost.
fn single_tap(qualifiers: &[&ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as Filter;
    use oracle_ir_grammar::model::mtg_types::SuperType;
    let mut predicate = controlled_permanent();
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        required_subtypes,
        ..
    } = &mut predicate
    else {
        return None;
    };
    match qualifiers {
        [] => {}
        [Filter::CardType(kind)] => required_types.push(vocabulary::permanent_type(kind)?),
        [Filter::Subtype(kind)] => {
            if vocabulary::basic_land_type_name(kind).is_some() {
                required_types.push(crate::PermanentType::Land);
            }
            required_subtypes.push(vocabulary::permanent_subtype_name(kind)?.to_owned());
        }
        [
            Filter::CardType(CardType::Land),
            Filter::Supertype(SuperType::Snow),
        ]
        | [
            Filter::Supertype(SuperType::Snow),
            Filter::CardType(CardType::Land),
        ] => {
            return Some(crate::compiler_snow_predicate::controlled_snow_land(None));
        }
        [Filter::AnyOf(filters)] if filters.len() >= 2 => {
            let types = filters
                .iter()
                .map(|filter| {
                    let Filter::CardType(kind) = filter else {
                        return None;
                    };
                    vocabulary::permanent_type(kind)
                })
                .collect::<Option<Vec<_>>>()?;
            return Some(TargetSpecPredicate::SourceControllerPermanentTypes(types));
        }
        _ => return None,
    }
    Some(predicate)
}

/// Modal activations need a single tapped permanent.
pub(crate) fn tap_payment(selections: &[ir::CostObjectSelection]) -> Option<TargetSpecPredicate> {
    let AdditionalCostSpec::Exhaust(predicate) = fixed_tap_cost(selections, true)? else {
        return None;
    };
    Some(predicate)
}

/// CR 701.4a. The creature subtype applies both to the card revealed from
/// hand and the controlled permanent chosen on the battlefield. Neither
/// object has to be a creature. Count one is the catalog's witness bound.
pub(crate) fn behold_subtype(cost: &ir::Cost) -> Option<&str> {
    let [
        ir::CostPart::Behold {
            count: ir::Expr::Constant(1),
            what,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    beheld_subtype(what)
}

/// The subtype that the operand of a behold names.
fn beheld_subtype(what: &ir::Operand) -> Option<&str> {
    // "Behold a Jace": the payment matches any subtype.
    if let ir::Operand::Filter(ir::ObjectFilter::Subtype(kind)) = what {
        return vocabulary::permanent_subtype_name(kind);
    }
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = what
    else {
        return None;
    };
    let [
        ir::Operand::Vocabulary {
            family: vocabulary,
            form: subtype,
        },
    ] = operands.as_slice()
    else {
        return None;
    };
    (family == "CardsInHand"
        && form == "IsCreatureType"
        && vocabulary == "CreatureType"
        && vizier_content_magic::is_creature_subtype(subtype))
    .then_some(subtype.as_str())
}

pub(super) fn behold(
    subtype: &str,
    or_pay: Option<u16>,
    grants_flash: bool,
    hand_only: bool,
) -> AdditionalCostSpec {
    AdditionalCostSpec::Extension(AdditionalCostExtension::Behold {
        quality: BeholdQuality::Subtype(subtype.to_owned()),
        or_pay,
        grants_flash,
        hand_only,
        exiled: false,
    })
}

/// The creature type of "reveal a Pirate card from your hand" (701.20a).
/// The reveal takes a card from hand alone, where a behold also takes a
/// permanent.
pub(super) fn revealed_creature_type(cost: &ir::Cost) -> Option<&'static str> {
    let [
        ir::CostPart::Reveal {
            count: ir::Count::Exactly(ir::Expr::Constant(1)),
            filter: ir::ObjectFilter::Subtype(subtype),
            random: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    vocabulary::creature_type_name(subtype)
}

/// Either behold or reveal once, or choose the single generic mana payment
/// (601.2b). Refuse other alternatives, counts and mana kinds at their own
/// node.
pub(super) fn behold_payment(
    lowering: &mut Lowering,
    payment: &ir::Cost,
    grants_flash: bool,
) -> Lowered<AdditionalCostSpec> {
    let (witness, or_pay) = match payment.parts.as_slice() {
        [ir::CostPart::Behold { .. }] => (payment, None),
        [choice @ ir::CostPart::Choice(options)] if !grants_flash => {
            let [witness, mana] = options.as_slice() else {
                return slot(lowering, choice, "behold alternatives");
            };
            let [ir::CostPart::Mana(symbols)] = mana.parts.as_slice() else {
                return Err(lowering.refuse(
                    "Cost",
                    choice,
                    NodeCapability::Engine("behold with a payment that is not generic mana alone"),
                ));
            };
            let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() else {
                return Err(lowering.refuse("Cost", mana, NodeCapability::Slot("generic payment")));
            };
            let Some(amount) = u16::try_from(*amount).ok().filter(|n| *n > 0) else {
                return Err(lowering.refuse("Cost", mana, NodeCapability::Slot("generic amount")));
            };
            (witness, Some(amount))
        }
        _ => return Err(lowering.refuse("Cost", payment, NodeCapability::Slot("behold payment"))),
    };
    let revealed = revealed_creature_type(witness);
    let Some(subtype) = revealed.or_else(|| behold_subtype(witness)) else {
        return Err(lowering.refuse(
            "Cost",
            witness,
            NodeCapability::Engine("a behold or a reveal of other than one creature subtype"),
        ));
    };
    Ok(behold(subtype, or_pay, grants_flash, revealed.is_some()))
}

/// The cards that "reveal a creature card from your hand" takes: a color, a
/// creature or a colorless creature (rule 701.20a).
pub(super) fn revealed_card(filter: &ir::ObjectFilter) -> Option<RevealedCard> {
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some(RevealedCard::Any);
    }
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    if matches!(filter, ir::ObjectFilter::CardType(CardType::Artifact)) {
        return Some(RevealedCard::Artifact);
    }
    if matches!(filter, ir::ObjectFilter::State(ir::ObjectState::HasX)) {
        return Some(RevealedCard::ManaCostWithX);
    }
    if let ir::ObjectFilter::AllOf(parts) = filter
        && let [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::Property {
                property: ir::Property::Power,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::GreaterOrEqual,
                        value: ir::Expr::Constant(power),
                    },
            },
        ] = parts.as_slice()
    {
        return u8::try_from(*power)
            .ok()
            .filter(|power| *power < 128)
            .map(RevealedCard::CreaturePowerAtLeast);
    }
    let (mut creature, mut colorless, mut color) = (false, false, None);
    for part in parts {
        if matches!(part, ir::ObjectFilter::CardType(CardType::Creature)) {
            creature = true;
        } else if matches!(part, ir::ObjectFilter::Colorless) {
            colorless = true;
        } else if let ir::ObjectFilter::Color(named) = part {
            color = Some(
                vocabulary::fixed_color(named)
                    .filter(|color| *color != crate::ManaColor::Colorless)?,
            );
        } else if !matches!(part, ir::ObjectFilter::IsCard) {
            return None;
        }
    }
    match (creature, colorless, color) {
        (true, false, None) => Some(RevealedCard::Creature),
        (true, true, None) => Some(RevealedCard::ColorlessCreature),
        (false, false, Some(color)) => Some(RevealedCard::Color(color)),
        _ => None,
    }
}

/// "Behold a Kithkin and exile it" (rules 607.2a and 701.4a): one object of
/// one subtype, with no other route.
pub(super) fn behold_and_exile(what: &ir::Operand) -> Option<AdditionalCostSpec> {
    let subtype = beheld_subtype(what)?;
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::Behold {
            quality: BeholdQuality::Subtype(subtype.to_owned()),
            or_pay: None,
            grants_flash: false,
            hand_only: false,
            exiled: true,
        },
    ))
}

/// The generic component payable by tapping artifacts and creatures
/// remains separate from all other casting costs (701.67b).
pub(crate) fn waterbend_cast(symbols: &[ir::ManaSymbol]) -> Option<AdditionalCostSpec> {
    let [ir::ManaSymbol::Generic(amount)] = symbols else {
        return None;
    };
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::Waterbend(u16::try_from(*amount).ok()?),
    ))
}

pub(crate) fn announced_removal(
    removals: &[ir::CounterRemoval],
) -> Option<&oracle_ir::counter::CounterKind> {
    use ir::{Count, Expr, ObjectRef, ObjectSet, PlayerRef, Recipients};
    let [
        ir::CounterRemoval {
            player: PlayerRef::AbilityController,
            recipients: Recipients::Objects(ObjectSet::One(ObjectRef::Source)),
            kind: Some(counter),
            // "Any number" is a choice that the payer announces, as X is.
            amount: ir::CounterAmount::Count(Count::Exactly(Expr::AnnouncedX) | Count::AnyNumber),
            selection: None,
        },
    ] = removals
    else {
        return None;
    };
    Some(counter)
}
/// Reveal the source in its controller's hand for forecast (702.57a).
/// The grammar does not retain the card/creature display wording; attributed
/// source display supplies that wording independently of this payment.
pub(super) fn forecast_reveal(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    count: &ir::Count,
    filter: &ir::ObjectFilter,
    random: bool,
    forecast: bool,
) -> Lowered<AdditionalCostSpec> {
    if forecast
        && lowering.zones.as_deref() == Some(&[crate::AbilityZone::Hand])
        && matches!(count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
        && !random
    {
        Ok(AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::ForecastReveal {
                creature_word: false,
            },
        ))
    } else {
        let gap = super::cost_gaps::printed(part);
        Err(lowering.refuse("CostPart", part, gap))
    }
}

/// The resolution payment can exile a chosen number of permanents created by
/// this source. The receipt is the number actually moved, not the choice size.
pub(super) fn created_token_exile(part: &ir::CostPart) -> Option<crate::ResolutionPaymentCostSpec> {
    let ir::CostPart::Move {
        selections,
        destination,
    } = part
    else {
        return None;
    };
    let ir::MovementDestination::Exile {
        arrival,
        visibility: ir::ExileVisibility::FaceUp,
    } = destination
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::AnyNumber),
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter: ir::ObjectFilter::AllOf(filters),
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    if !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || filters.len() != 2
        || !filters.iter().any(|f| matches!(f, ir::ObjectFilter::Token))
        || !filters
            .iter()
            .any(|f| matches!(f, ir::ObjectFilter::CreatedWith(ir::ObjectRef::Source)))
    {
        return None;
    }
    Some(crate::ResolutionPaymentCostSpec::MoveSelectedPermanents {
        mandatory: false,
        destination: crate::AbilityZone::Exile,
        selection: crate::ability_spec::ResolutionPermanentSelectionSpec {
            permanent_types: Vec::new(),
            required_subtypes: Vec::new(),
            color: None,
            tapped: None,
            excluded_keywords: Vec::new(),
            controller: None,
            creator: Some(crate::ResolutionObjectDefinition::Source),
            object: None,
        },
        quantity_variable: 1,
        minimum: 0,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        exact_source_counter: None,
    })
}

/// A resolution-time optional choice of one nonland card from its payer's hand
/// for face-up exile. The consumer binds the performed cost object separately.
pub(super) fn exile_nonland_hand(cost: &ir::Cost) -> bool {
    let [
        ir::CostPart::Move {
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
            selections,
        },
    ] = cost.parts.as_slice()
    else {
        return false;
    };
    arrival.counters.is_empty()
        && arrival.states.is_empty()
        && matches!(selections.as_slice(), [ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects: ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Card,
                scope: ir::ZoneScope::Players { players: ir::PlayerSet::One(ir::PlayerRef::AbilityController), zone: ir::EventZone::Hand },
                filter: ir::ObjectFilter::Not(land),
            },
        }] if matches!(land.as_ref(), ir::ObjectFilter::CardType(CardType::Land)))
}

#[cfg(test)]
#[test]
fn distributed_removal_requires_controlled_permanents_and_positive_minimum() {
    let original = serde_json::json!({"RemoveCounters":{"removals":[{
        "amount":{"AmongThem":{"AtLeast":{"args":1,"kind":"Constant"}}},
        "kind":{"PowerToughness":[1,1]}, "player":{"kind":"AbilityController"},
        "recipients":{"args":{"args":{"filter":{"args":[
            {"args":"Artifact","kind":"CardType"},
            {"args":{"args":{"kind":"AbilityController"},"kind":"One"},"kind":"ControlledBy"}
        ],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"},"kind":"Objects"},
        "selection":null
    }]}});
    let accepted = |value: serde_json::Value| {
        let part: ir::CostPart = serde_json::from_value(value).unwrap();
        if let ir::CostPart::RemoveCounters { removals } = part {
            distributed_removal(&mut Lowering::default(), &removals)
        } else {
            panic!("expected counter removal")
        }
    };
    assert!(accepted(original.clone()).is_some());
    for (pointer, value) in [
        (
            "/RemoveCounters/removals/0/amount/AmongThem/AtLeast/args",
            serde_json::json!(0),
        ),
        (
            "/RemoveCounters/removals/0/recipients/args/args/filter/args/1/args/args/kind",
            serde_json::json!("Active"),
        ),
    ] {
        let mut changed = original.clone();
        *changed.pointer_mut(pointer).unwrap() = value;
        assert!(accepted(changed).is_none());
    }
}

#[cfg(test)]
mod commander_color_life_cost_tests {
    use super::{AdditionalCostSpec, NumberExpr, NumberQuery, game_count, lower_life};
    use crate::oracle_node::context::Lowering;
    use oracle_ir_grammar::model::ir;

    fn player_number(player: ir::PlayerRef, number: ir::PlayerNumber) -> ir::Expr {
        ir::Expr::PlayerNumber { player, number }
    }

    #[test]
    fn commander_identity_is_a_controller_life_cost_only() {
        let amount = player_number(
            ir::PlayerRef::AbilityController,
            ir::PlayerNumber::CommanderColorIdentity,
        );
        let part = ir::CostPart::Life(amount.clone());
        assert!(matches!(
            lower_life(&mut Lowering::default(), &part, &amount),
            Ok(AdditionalCostSpec::PayLife(NumberExpr::Extension(
                NumberQuery::ControllerCommanderColorCount
            )))
        ));
        // Other cost amounts cannot acquire this query through game_count.
        assert!(game_count(&amount).is_none());
        let multiplied = ir::Expr::Multiply(Box::new(ir::Expr::Constant(2)), Box::new(amount));
        let part = ir::CostPart::Life(multiplied.clone());
        assert!(lower_life(&mut Lowering::default(), &part, &multiplied).is_err());
    }

    #[test]
    fn other_players_and_other_player_numbers_remain_refused() {
        for amount in [
            player_number(
                ir::PlayerRef::Active,
                ir::PlayerNumber::CommanderColorIdentity,
            ),
            player_number(ir::PlayerRef::AbilityController, ir::PlayerNumber::Life),
        ] {
            let part = ir::CostPart::Life(amount.clone());
            assert!(lower_life(&mut Lowering::default(), &part, &amount).is_err());
        }
        let amount = ir::Expr::Constant(2);
        let part = ir::CostPart::Life(amount.clone());
        assert!(matches!(
            lower_life(&mut Lowering::default(), &part, &amount),
            Ok(AdditionalCostSpec::PayLife(NumberExpr::Constant(2)))
        ));
    }

    #[test]
    fn war_room_printed_cost_lowers_to_commander_color_query() {
        let source = crate::oracle_node::tests::probe_source(
            "Land",
            "{T}: Add {C}.\n{3}, {T}, Pay life equal to the number of colors in your commanders' color identity: Draw a card.",
        );
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .expect("grammar")
            .compile_with_path(&source, &crate::default_ruleset().expect("ruleset"));
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let card = result.expect("commander color life cost");
        assert!(matches!(
            card.abilities[1].spec.additional_costs.as_slice(),
            [AdditionalCostSpec::PayLife(NumberExpr::Extension(
                NumberQuery::ControllerCommanderColorCount
            ))]
        ));
    }
}
