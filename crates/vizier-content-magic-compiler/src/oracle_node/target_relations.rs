//! What the targets of one slot must hold together, and "another target"
//! (rules 115.3, 601.2c and 608.2b).

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::filter_number::Bound;
use super::target_bound;
use crate::{TargetSpecPredicate, TargetSpecPredicateInput};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{TargetLimit, TargetRelation, TargetTotal};

/// How one printed constraint reaches the group.
enum Stated<'target> {
    /// Every target has one controller.
    SameController,
    /// Every target has one owner.
    SameOwner,
    Relation(TargetRelation<TargetSpecPredicateInput>),
    /// The game draws the targets: the chooser of the group says it.
    ByChance,
    /// A total whose limit the game still has to read.
    Total(TargetTotal, &'target ir::Expr),
}

fn stated(constraint: &ir::SelectionConstraint, base: u16) -> Result<Stated<'_>, &'static str> {
    use ir::DistinctProperty as Distinct;
    use ir::SelectionConstraint as C;
    let relation = match constraint {
        C::DifferentNames => TargetRelation::DifferentNames,
        C::DifferentControllers => TargetRelation::DifferentControllers,
        C::DifferentOwners => TargetRelation::DifferentOwners,
        C::DifferentProperty(ir::Property::ManaValue) => TargetRelation::DifferentManaValues,
        C::DifferentProperty(ir::Property::Power) => TargetRelation::DifferentPowers,
        C::NoCommonProperty(property) => match property {
            Distinct::Names => TargetRelation::DifferentNames,
            Distinct::Controllers => TargetRelation::DifferentControllers,
            Distinct::Owners => TargetRelation::DifferentOwners,
            Distinct::ManaValues => TargetRelation::DifferentManaValues,
            Distinct::Powers => TargetRelation::DifferentPowers,
            Distinct::CardTypes
            | Distinct::CreatureTypes
            | Distinct::Colors
            | Distinct::BasicLandTypes
            | Distinct::LandTypes
            | Distinct::Toughness
            | Distinct::PlaneswalkerTypes
            | Distinct::CounterTypes
            | Distinct::PermanentTypes
            | Distinct::ManaCosts
            | Distinct::ColorPairs
            | Distinct::UnlockedDoorNames => {
                return Err("targets that share no value of this quality");
            }
        },
        C::CommonProperty(property) => match property {
            Distinct::Controllers => return Ok(Stated::SameController),
            Distinct::Owners => return Ok(Stated::SameOwner),
            Distinct::CardTypes => TargetRelation::SharedCardType,
            Distinct::CreatureTypes => TargetRelation::SharedCreatureType,
            Distinct::Names
            | Distinct::ManaValues
            | Distinct::Powers
            | Distinct::Colors
            | Distinct::BasicLandTypes
            | Distinct::LandTypes
            | Distinct::Toughness
            | Distinct::PlaneswalkerTypes
            | Distinct::CounterTypes
            | Distinct::PermanentTypes
            | Distinct::ManaCosts
            | Distinct::ColorPairs
            | Distinct::UnlockedDoorNames => return Err("targets that share this quality"),
        },
        C::OneForEachCardType(ir::CardTypeDomain::All) => TargetRelation::OneOfEachCardType,
        C::OneForEach(classes) if each_color(classes) => TargetRelation::OneOfEachColor,
        C::DifferentFromTarget(slot) => TargetRelation::OtherThanTargets {
            target_group: slot
                .0
                .checked_sub(base)
                .and_then(|place| place.checked_add(1))
                .ok_or("another target of an earlier group")?,
        },
        C::TotalProperty {
            property,
            comparison: ir::Comparison::LessOrEqual,
            amount,
        } => {
            let Some(total) = total_of(property) else {
                return Err("a total of this property over chosen targets");
            };
            return Ok(Stated::Total(total, amount));
        }
        C::TotalProperty { .. } => return Err("a total of targets that is no upper limit"),
        // Who chooses, not what the targets hold together.
        C::AtRandom => return Ok(Stated::ByChance),
        C::OneForEach(_) | C::OneForEachCardType(_) => return Err("one target of each class"),
        C::TotalManaSymbols { .. } => return Err("a total of mana symbols over chosen targets"),
        C::SharesLimitWith(_) => return Err("a count limit that two target slots share"),
        C::DifferentProperty(_)
        | C::DistinctCount { .. }
        | C::AllSameProperty(_)
        | C::CanMoveTo { .. }
        | C::NamedAfterOneEach(_)
        | C::Unpicked
        | C::AllWithChosenName
        | C::Primitive { .. } => return Err("target group relation"),
    };
    Ok(Stated::Relation(relation))
}

/// "Of each color": one class for each of the five colors.
fn each_color(classes: &[ir::ObjectFilter]) -> bool {
    let colors = [
        ir::ManaColor::White,
        ir::ManaColor::Blue,
        ir::ManaColor::Black,
        ir::ManaColor::Red,
        ir::ManaColor::Green,
    ];
    classes.len() == colors.len()
        && colors.iter().all(|color| {
            classes
                .iter()
                .any(|class| matches!(class, ir::ObjectFilter::Color(stated) if stated == color))
        })
}

/// The engine part that the constraints of a slot still need, if any.
pub(super) fn gap(target: &ir::TargetSpec) -> Option<&'static str> {
    target
        .constraints
        .iter()
        .find_map(|constraint| stated(constraint, 0).err())
}

/// The words of a slot that compare with what an earlier slot chose, as
/// relations of the two answers, and the slot without those words.
pub(super) fn of_earlier_slots(
    scope: &Scope,
    target: &ir::TargetSpec,
) -> Option<(
    ir::TargetSpec,
    Vec<TargetRelation<TargetSpecPredicateInput>>,
)> {
    // One earlier slot with one target stands for "it" and "that player".
    let single = |slot: u16| {
        (slot < target.slot.0
            && (scope.bindings.sole_target(slot).is_some()
                || scope
                    .bindings
                    .group(slot)
                    .is_some_and(|group| group.maximum == 1)))
        .then(|| scope.bindings.announced_group(slot))
        .flatten()
    };
    let announced = |slot: u16| {
        (slot < target.slot.0)
            .then(|| scope.bindings.announced_group(slot))
            .flatten()
    };
    let members = if let ir::ObjectFilter::AllOf(members) = &target.filter {
        members.as_slice()
    } else {
        std::slice::from_ref(&target.filter)
    };
    let mut relations = Vec::new();
    let mut kept = Vec::new();
    let permanent_target = matches!(
        &target.kind,
        ir::TargetKind::Object(domain) if domain.kind == ir::ObjectKind::Permanent
    );
    for member in members {
        if let Some((rest, relation)) = earlier_member(member, single, announced, permanent_target)
        {
            // An object is not attached to itself.
            if let TargetRelation::AttachedToTargets { target_group } = relation {
                relations.push(TargetRelation::OtherThanTargets { target_group });
            }
            kept.extend(rest);
            relations.push(relation);
        } else {
            kept.push(member.clone());
        }
    }
    let mut rest = target.clone();
    if let Some(ir::PlayerSet::OthersThan(ir::PlayerRef::Target { slot, index: 0 })) =
        &target.players
        && let Some(target_group) = single(slot.0)
    {
        rest.players = Some(ir::PlayerSet::All);
        relations.push(TargetRelation::OtherThanTargets { target_group });
    }
    if relations.is_empty() {
        return None;
    }
    rest.filter = if kept.len() > 1 {
        ir::ObjectFilter::AllOf(kept)
    } else {
        kept.pop().unwrap_or(ir::ObjectFilter::Any)
    };
    Some((rest, relations))
}

/// What one filter term says about an earlier slot, and what stays of it.
fn earlier_member(
    member: &ir::ObjectFilter,
    single: impl Fn(u16) -> Option<u16>,
    announced: impl Fn(u16) -> Option<u16>,
    permanent_target: bool,
) -> Option<(
    Option<ir::ObjectFilter>,
    TargetRelation<TargetSpecPredicateInput>,
)> {
    let seat = |players: &ir::PlayerSet| {
        let ir::PlayerSet::One(player) = players else {
            return None;
        };
        let slot = if let ir::PlayerRef::Target { slot, index: 0 } = player {
            slot.0
        } else if let ir::PlayerRef::PlayerOrControllerOf(recipients) = player
            && let ir::Recipients::Targets(slot) = recipients.as_ref()
        {
            slot.0
        } else if let ir::PlayerRef::ControllerOf(object) = player
            && let ir::ObjectRef::Target { slot, index: 0 } = object.as_ref()
        {
            slot.0
        } else {
            return None;
        };
        single(slot)
    };
    if let ir::ObjectFilter::Not(excluded) = member
        && let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index: 0 }) =
            excluded.as_ref()
    {
        let target_group = single(slot.0)?;
        return Some((None, TargetRelation::OtherThanTargets { target_group }));
    }
    if permanent_target
        && let ir::ObjectFilter::AttachedTo(host) = member
        && let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index: 0 }) =
            host.as_ref()
    {
        let target_group = single(slot.0)?;
        return Some((None, TargetRelation::AttachedToTargets { target_group }));
    }
    // "Another target" than any of an earlier group.
    if let ir::ObjectFilter::Not(excluded) = member
        && let ir::ObjectFilter::InSet(set) = excluded.as_ref()
        && let ir::ObjectSet::Targets(slot) = set.as_ref()
    {
        let target_group = announced(slot.0)?;
        return Some((None, TargetRelation::OtherThanTargets { target_group }));
    }
    if let ir::ObjectFilter::Shares {
        property,
        with: ir::ObjectRef::Target { slot, index: 0 },
    } = member
        && permanent_target
    {
        let permanent = match property {
            ir::DistinctProperty::CardTypes => false,
            ir::DistinctProperty::PermanentTypes => true,
            ir::DistinctProperty::Names
            | ir::DistinctProperty::Controllers
            | ir::DistinctProperty::Owners
            | ir::DistinctProperty::ManaValues
            | ir::DistinctProperty::Powers
            | ir::DistinctProperty::CreatureTypes
            | ir::DistinctProperty::Colors
            | ir::DistinctProperty::BasicLandTypes
            | ir::DistinctProperty::LandTypes
            | ir::DistinctProperty::Toughness
            | ir::DistinctProperty::PlaneswalkerTypes
            | ir::DistinctProperty::CounterTypes
            | ir::DistinctProperty::ManaCosts
            | ir::DistinctProperty::ColorPairs
            | ir::DistinctProperty::UnlockedDoorNames => return None,
        };
        let relation = TargetRelation::SharesTypeWithTargets {
            target_group: single(slot.0)?,
            permanent,
            listed: 0,
        };
        return Some((None, relation));
    }
    // "Shares one of those types with it": any of the listed types counts.
    if permanent_target && let Some((slot, listed)) = listed_types(member) {
        let relation = TargetRelation::SharesTypeWithTargets {
            target_group: single(slot)?,
            permanent: false,
            listed,
        };
        return Some((None, relation));
    }
    if permanent_target && let Some(relation) = at_most_earlier(member, &single) {
        return Some((None, relation));
    }
    if let ir::ObjectFilter::ControlledBy(players) = member {
        let target_group = seat(players)?;
        let relation = TargetRelation::ControlledByTargetPlayer { target_group };
        return Some((None, relation));
    }
    if let ir::ObjectFilter::InZone(ir::ZoneScope::Players { zone, players }) = member {
        let target_group = seat(players)?;
        let rest = ir::ObjectFilter::InZone(ir::ZoneScope::Shared(zone.clone()));
        let relation = TargetRelation::ControlledByTargetPlayer { target_group };
        return Some((Some(rest), relation));
    }
    None
}

/// The earlier slot and the listed types of "shares one of those types with
/// it", one bit for each permanent type. The grammar writes a choice of such
/// words for one list.
fn listed_types(member: &ir::ObjectFilter) -> Option<(u16, u8)> {
    if let ir::ObjectFilter::AnyOf(choices) = member {
        let mut all = choices.iter().map(listed_types);
        let (slot, first) = all.next()??;
        return all.try_fold((slot, first), |(slot, mask), next| {
            let (other, more) = next?;
            (other == slot).then_some((slot, mask | more))
        });
    }
    let ir::ObjectFilter::SharesTypeFrom {
        types,
        with: ir::ObjectRef::Target { slot, index: 0 },
    } = member
    else {
        return None;
    };
    let mut mask = 0;
    for card_type in types {
        let kind = super::vocabulary::permanent_type(card_type)?;
        mask |= 1 << kind as u8;
    }
    (mask != 0).then_some((slot.0, mask))
}

/// The number of an object that a group can total or bound.
fn total_of(property: &ir::Property) -> Option<TargetTotal> {
    if let ir::Property::Power = property {
        Some(TargetTotal::Power)
    } else if let ir::Property::Toughness = property {
        Some(TargetTotal::Toughness)
    } else if let ir::Property::ManaValue = property {
        Some(TargetTotal::ManaValue)
    } else {
        None
    }
}

/// "With equal or lesser mana value": a number that is no greater than the
/// same number of the one target of an earlier slot.
fn at_most_earlier(
    member: &ir::ObjectFilter,
    single: impl Fn(u16) -> Option<u16>,
) -> Option<TargetRelation<TargetSpecPredicateInput>> {
    let ir::ObjectFilter::Property { property, test } = member else {
        return None;
    };
    let ir::NumberTest::Compare {
        comparison: ir::Comparison::LessOrEqual,
        value,
    } = test
    else {
        return None;
    };
    let ir::Expr::ObjectProperty {
        object: ir::ObjectRef::Target { slot, index: 0 },
        property: compared,
        information: ir::Information::CurrentOrLastKnown,
    } = value
    else {
        return None;
    };
    let number = total_of(property)?;
    if total_of(compared) != Some(number) {
        return None;
    }
    Some(TargetRelation::AtMostTargets {
        target_group: single(slot.0)?,
        number,
    })
}

/// `predicate` with the relation inside what states a count.
pub(super) fn related(
    predicate: TargetSpecPredicate,
    relation: TargetRelation<TargetSpecPredicateInput>,
) -> TargetSpecPredicate {
    let wrapped = |inner| TargetSpecPredicate::Related { relation, inner };
    if let TargetSpecPredicate::UpToCount { count, inner } = predicate {
        TargetSpecPredicate::UpToCount {
            count,
            inner: Box::new(wrapped(inner)),
        }
    } else {
        wrapped(Box::new(predicate))
    }
}

/// `predicate` wrapped in what the slot states about its targets together.
/// A relation among the targets of a group of one holds by itself.
pub(super) fn wrap(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    mut predicate: TargetSpecPredicate,
    maximum: u16,
) -> Lowered<TargetSpecPredicate> {
    for constraint in target.constraints.iter().rev() {
        let stated = stated(constraint, scope.bindings.slot_base)
            .map_err(|gap| lowering.refuse("TargetSpec", target, NodeCapability::Engine(gap)))?;
        let another = matches!(
            stated,
            Stated::Relation(TargetRelation::OtherThanTargets { .. })
        );
        if matches!(stated, Stated::Relation(TargetRelation::DifferentOwners))
            && of_opponents(&target.filter)
        {
            scope.bindings.one_per_opponent_groups.insert(target.slot.0);
        }
        if maximum <= 1 && !another && !matches!(stated, Stated::Total(..)) {
            continue;
        }
        if let Stated::Relation(TargetRelation::OtherThanTargets { target_group }) = &stated
            && scope
                .bindings
                .announced_group(target.slot.0)
                .is_none_or(|own| *target_group >= own)
        {
            let gap = NodeCapability::Engine("another target of a later group");
            return Err(lowering.refuse("TargetSpec", target, gap));
        }
        let inner = Box::new(predicate);
        predicate = match stated {
            Stated::SameController => {
                scope
                    .bindings
                    .shared_controller_groups
                    .insert(target.slot.0);
                TargetSpecPredicate::SameController(inner)
            }
            Stated::SameOwner => TargetSpecPredicate::SameOwner(inner),
            Stated::ByChance => *inner,
            Stated::Relation(relation) => TargetSpecPredicate::Related { relation, inner },
            Stated::Total(property, amount) => {
                let limit = total_limit(lowering, scope, amount)?;
                TargetSpecPredicate::Related {
                    relation: TargetRelation::TotalAtMost { property, limit },
                    inner,
                }
            }
        };
    }
    Ok(predicate)
}

/// Whether each object that passes the filter is owned by an opponent of the
/// controller.
fn of_opponents(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(of_opponents)
    } else {
        matches!(
            filter,
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
        )
    }
}

fn total_limit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    amount: &ir::Expr,
) -> Lowered<TargetLimit<TargetSpecPredicateInput>> {
    if let ir::Expr::Constant(value) = amount
        && let Ok(value) = i32::try_from(*value)
    {
        return Ok(TargetLimit::Constant(value));
    }
    Ok(match target_bound::lower(lowering, scope, amount)? {
        Bound::Announced => TargetLimit::Input(TargetSpecPredicateInput::ChosenX),
        Bound::Counted(value) => TargetLimit::Input(TargetSpecPredicateInput::Counted(value)),
        Bound::Printed(value) => match i32::try_from(value) {
            Ok(value) => TargetLimit::Constant(value),
            Err(_) => return Err(total_gap(lowering, amount)),
        },
        Bound::Computed(_) | Bound::Captured => return Err(total_gap(lowering, amount)),
        Bound::EventObject(number) => {
            TargetLimit::Input(TargetSpecPredicateInput::EventObject(number))
        }
    })
}

fn total_gap(lowering: &mut Lowering, amount: &ir::Expr) -> super::context::Refused {
    let gap = NodeCapability::Engine("a total limit that the targets cannot read");
    lowering.refuse("Expr", amount, gap)
}
