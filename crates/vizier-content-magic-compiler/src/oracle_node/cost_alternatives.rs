//! "A or B" costs. The payer chooses one alternative as the cost is determined
//! (rules 601.2b and 602.2b). Each alternative is a full cost by itself.
use super::activation::NodeActivation;
use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::NodeAbility;
use super::{cost, group, mechanic_cast, vocabulary};
use crate::ability_spec::{
    DiscardAlternativeSpec, ObjectlessAlternativeSpec, PermanentAlternativeSpec,
};
use crate::{
    ActivationSourceDisposition, AdditionalCostExtension, AdditionalCostSpec, ManaCostExpr,
    ManaKind, ManaSymbol, TargetSpecPredicate,
};
use oracle_ir_grammar::model::ir;
use vizier_content_magic::TargetObjectDomain;

const TYPE: &str = "CostPart";

fn slot<T>(lowering: &mut Lowering, part: &ir::CostPart, slot: &'static str) -> Lowered<T> {
    Err(lowering.refuse(TYPE, part, NodeCapability::Slot(slot)))
}

/// Which costs the context can state besides the chosen objects.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ManaAlternative {
    /// A spell adds the mana to its mana cost.
    Admitted,
    /// An activation has one mana cost, fixed before any choice.
    Refused,
}

/// Alternatives that a chosen object tells apart: at most one that takes a
/// permanent, at most one that discards a card, and at most one that takes no
/// object.
pub(super) fn lower(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    options: &[ir::Cost],
    mana: ManaAlternative,
) -> Lowered<AdditionalCostSpec> {
    let mut permanent = None;
    let mut discard = None;
    let mut otherwise = None;
    for option in options {
        let [alternative] = option.parts.as_slice() else {
            // `AdditionalCostDefinition::Alternatives` holds one cost in each.
            return Err(lowering.refuse(
                TYPE,
                part,
                NodeCapability::Engine("two costs in one alternative of a choice"),
            ));
        };
        let repeated = match alternative {
            ir::CostPart::Discard {
                count: ir::Expr::Constant(1),
                filter,
                random: false,
            } => {
                let object = if matches!(filter, ir::ObjectFilter::Any) {
                    None
                } else {
                    Some(cost::hand_card_predicate(lowering, filter)?)
                };
                discard.replace(DiscardAlternativeSpec { object }).is_some()
            }
            ir::CostPart::Sacrifice { objects, choose } => {
                let lowered =
                    cost::lower_sacrifice(lowering, alternative, objects, choose.as_ref())?;
                let AdditionalCostSpec::Sacrifice(predicate) = lowered else {
                    return slot(
                        lowering,
                        part,
                        "alternative sacrifice of several permanents",
                    );
                };
                permanent
                    .replace(PermanentAlternativeSpec::Sacrifice(predicate))
                    .is_some()
            }
            ir::CostPart::ChangeTapState {
                selections,
                tapped: true,
                symbol: false,
            } => {
                let lowered = cost::tap_cost(lowering, alternative, selections, true)?;
                let AdditionalCostSpec::Exhaust(predicate) = lowered else {
                    return slot(lowering, part, "alternative tap of several permanents");
                };
                permanent
                    .replace(PermanentAlternativeSpec::Tap(predicate))
                    .is_some()
            }
            ir::CostPart::Keyword {
                action: ir::CostKeyword::Blight,
                amount: Some(ir::Expr::Constant(amount)),
            } => {
                let Some(amount) = u16::try_from(*amount).ok().filter(|amount| *amount > 0) else {
                    return slot(lowering, part, "blight amount");
                };
                permanent
                    .replace(PermanentAlternativeSpec::Blight(amount))
                    .is_some()
            }
            ir::CostPart::Life(ir::Expr::Constant(amount)) => {
                let Some(amount) = u16::try_from(*amount).ok().filter(|amount| *amount > 0) else {
                    return slot(lowering, part, "life cost amount");
                };
                otherwise
                    .replace(ObjectlessAlternativeSpec::Life(amount))
                    .is_some()
            }
            ir::CostPart::Mana(symbols) => {
                // `additional_cost_alternatives::plan` leaves the mana to a
                // spell's mana cost; an activation's mana is fixed first.
                if mana == ManaAlternative::Refused {
                    return Err(lowering.refuse(
                        TYPE,
                        part,
                        NodeCapability::Engine(
                            "an activation whose mana depends on the chosen alternative",
                        ),
                    ));
                }
                let cost = mechanic_cast::declared_mana(lowering, option, symbols)?;
                if cost.symbols.contains(&ManaSymbol::Variable) {
                    return slot(lowering, part, "variable alternative mana");
                }
                otherwise
                    .replace(ObjectlessAlternativeSpec::Mana(cost))
                    .is_some()
            }
            ir::CostPart::ManaCostOf(_)
            | ir::CostPart::Move { .. }
            | ir::CostPart::Choice(_)
            | ir::CostPart::RemoveCounters { .. }
            | ir::CostPart::TapSymbol
            | ir::CostPart::Life(_)
            | ir::CostPart::Loyalty(_)
            | ir::CostPart::Discard { .. }
            | ir::CostPart::Draw { .. }
            | ir::CostPart::Mill { .. }
            | ir::CostPart::ChangeTapState { .. }
            | ir::CostPart::Constrained { .. }
            | ir::CostPart::Primitive { .. }
            | ir::CostPart::Reveal { .. }
            | ir::CostPart::Repeated { .. }
            | ir::CostPart::PlayerAction { .. }
            | ir::CostPart::Energy(_)
            | ir::CostPart::ManaWithX { .. }
            | ir::CostPart::Waterbend(_)
            | ir::CostPart::PutCounters(_)
            | ir::CostPart::Teamwork(_)
            | ir::CostPart::Keyword { .. }
            | ir::CostPart::DiscardHand
            | ir::CostPart::Exert(_)
            | ir::CostPart::Unattach(_)
            | ir::CostPart::Unspecialize(_)
            | ir::CostPart::Behold { .. }
            | ir::CostPart::RevealTop(_)
            | ir::CostPart::ExiledToGraveyard(_)
            | ir::CostPart::BeholdAndExile(_)
            | ir::CostPart::LifeEqualToOwnManaValue
            | ir::CostPart::ManaAnyNumberOfTimes(_)
            | ir::CostPart::ManaCostReduced { .. }
            | ir::CostPart::RevealChoice(_)
            | ir::CostPart::ManaXBounded { .. }
            | ir::CostPart::UnattachFrom { .. }
            | ir::CostPart::EnergyOneOrMore
            | ir::CostPart::EachPlayerAction { .. }
            | ir::CostPart::ManaReducedForEach { .. }
            | ir::CostPart::ObjectAction { .. }
            | ir::CostPart::ManaFromTreasure(_)
            | ir::CostPart::ShuffleFromHand
            | ir::CostPart::PlayFromTop(_)
            | ir::CostPart::SinglePlayersCards(_)
            | ir::CostPart::MoveCounters { .. }
            | ir::CostPart::WaterbendX { .. }
            | ir::CostPart::SpendPrintedResource { .. }
            | ir::CostPart::EnergyEqualToOwnManaValue => {
                return Err(lowering.refuse(
                    TYPE,
                    alternative,
                    // `PermanentAlternative`, `DiscardAlternative` and
                    // `ObjectlessAlternative` are the alternatives there are.
                    NodeCapability::Engine("a cost alternative that no alternative kind states"),
                ));
            }
        };
        if repeated {
            // `Alternatives` holds one alternative of each kind.
            return Err(lowering.refuse(
                TYPE,
                part,
                NodeCapability::Engine("two alternatives of one kind in one cost"),
            ));
        }
    }
    if permanent.is_none() && discard.is_none() {
        return slot(
            lowering,
            part,
            "alternatives without an object need a choice",
        );
    }
    Ok(AdditionalCostSpec::Extension(
        match (permanent, discard, otherwise) {
            // A sacrifice by card type or mana has its own catalog form.
            (
                Some(PermanentAlternativeSpec::Sacrifice(
                    predicate @ TargetSpecPredicate::PermanentTypes(_),
                )),
                None,
                Some(ObjectlessAlternativeSpec::Mana(mana)),
            ) if mana
                .symbols
                .iter()
                .all(|symbol| matches!(symbol, ManaSymbol::Generic(_) | ManaSymbol::Kind(_))) =>
            {
                match mana.symbols.as_slice() {
                    [ManaSymbol::Generic(amount)] => match u16::try_from(amount.to_owned()) {
                        Ok(amount) if amount > 0 => {
                            AdditionalCostExtension::SacrificePermanentOrPay { predicate, amount }
                        }
                        Ok(_) | Err(_) => return slot(lowering, part, "alternative mana amount"),
                    },
                    _ => AdditionalCostExtension::SacrificePermanentOrPayMana { predicate, mana },
                }
            }
            (permanent, discard, otherwise) => AdditionalCostExtension::Alternatives {
                permanent,
                discard,
                otherwise,
            },
        },
    ))
}

/// Whether the activation joins alternatives with a part that the engine
/// cannot pay beside them: a second object cost, or a source that leaves or
/// is tapped while it can also be the chosen permanent (rule 601.2h).
pub(super) fn conflicts(activation: &NodeActivation) -> bool {
    activation.additional_costs.iter().any(|cost| {
        let AdditionalCostSpec::Extension(AdditionalCostExtension::Alternatives {
            permanent, ..
        }) = cost
        else {
            return false;
        };
        activation.additional_costs.len() > 1
            || activation.source_disposition != ActivationSourceDisposition::None
            || (activation.taps_source
                && matches!(permanent, Some(PermanentAlternativeSpec::Tap(_))))
    })
}

/// The choice part of an activation cost: one hybrid symbol, or objects that
/// state the alternative. Whether a part is now repeated.
pub(super) fn in_activation(
    lowering: &mut Lowering,
    activation: &mut NodeActivation,
    part: &ir::CostPart,
    options: &[ir::Cost],
) -> Lowered<bool> {
    if let Some(cost) = owned_or_suspended_removal(lowering, options)? {
        activation.additional_costs.push(cost);
        return Ok(false);
    }
    let Some(choice) = hybrid(lowering, options) else {
        let cost = lower(lowering, part, options, ManaAlternative::Refused)?;
        activation.additional_costs.push(cost);
        return Ok(false);
    };
    let repeated_tap = choice.taps_source && std::mem::replace(&mut activation.taps_source, true);
    Ok(activation.mana_cost.replace(choice.cost).is_some() || repeated_tap)
}

/// The two alternatives of "a permanent you control or suspended card you own".
struct OwnedOrSuspended<'a> {
    permanents: &'a ir::ObjectFilter,
    suspended: &'a ir::ObjectFilter,
    counters: [&'a oracle_ir::counter::CounterKind; 2],
}

fn owned_or_suspended(options: &[ir::Cost]) -> Option<OwnedOrSuspended<'_>> {
    use ir::{ObjectFilter as F, PlayerRef as P, PlayerSet};
    let [first, second] = options else {
        return None;
    };
    let (permanents, first_counter) = one_counter(
        first,
        &ir::EventZone::Battlefield,
        &ir::ObjectKind::Permanent,
    )?;
    let (suspended, second_counter) =
        one_counter(second, &ir::EventZone::Exile, &ir::ObjectKind::Card)?;
    let controlled = matches!(
        permanents,
        F::ControlledBy(PlayerSet::One(P::AbilityController))
    );
    let owned = matches!(suspended, F::AllOf(terms) if matches!(
        terms.as_slice(),
        [
            F::State(ir::ObjectState::Suspended),
            F::OwnedBy(PlayerSet::One(P::AbilityController)),
        ]
    ));
    (controlled && owned).then_some(OwnedOrSuspended {
        permanents,
        suspended,
        counters: [first_counter, second_counter],
    })
}

/// "Remove a time counter from a permanent you control or suspended card you
/// own" is one removal from one chosen object of two kinds (rule 601.2h). The
/// payment reads each of the two zones once.
fn owned_or_suspended_removal(
    lowering: &mut Lowering,
    options: &[ir::Cost],
) -> Lowered<Option<AdditionalCostSpec>> {
    let Some(shape) = owned_or_suspended(options) else {
        return Ok(None);
    };
    let OwnedOrSuspended {
        permanents,
        suspended,
        counters: [first_counter, second_counter],
    } = shape;
    let counter = vocabulary::counter_kind(lowering, first_counter)?;
    if vocabulary::counter_kind(lowering, second_counter)? != counter {
        return Ok(None);
    }
    let reads = super::filter::Reads {
        source: true,
        ..super::filter::Reads::default()
    };
    let mut kinds = Vec::with_capacity(2);
    let mut inputs = Vec::new();
    for (domain, filter) in [
        (TargetObjectDomain::Permanent, permanents),
        (TargetObjectDomain::Exile, suspended),
    ] {
        let TargetSpecPredicate::ObjectMatching {
            predicate,
            inputs: read,
            ..
        } = cost::object_predicate(lowering, filter, reads, "counter removal predicate")?
        else {
            return Ok(None);
        };
        // The two predicates read one list of operands.
        if inputs.is_empty() {
            inputs = read;
        } else if !read.is_empty() && read != inputs {
            return Ok(None);
        }
        kinds.push((domain, predicate));
    }
    Ok(Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::RemoveCountersExact {
            predicate: TargetSpecPredicate::KindsMatching { kinds, inputs },
            counter,
            count: 1,
        },
    )))
}

/// The filter and the kind of a cost that takes one counter of a stated kind
/// from one object of `zone` that the payer chooses.
fn one_counter<'a>(
    cost: &'a ir::Cost,
    zone: &ir::EventZone,
    kind: &ir::ObjectKind,
) -> Option<(&'a ir::ObjectFilter, &'a oracle_ir::counter::CounterKind)> {
    let [ir::CostPart::RemoveCounters { removals }] = cost.parts.as_slice() else {
        return None;
    };
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients:
                ir::Recipients::Objects(ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(found),
                    kind: objects,
                    filter,
                }),
            kind: Some(counter),
            amount: ir::CounterAmount::Count(ir::Count::Exactly(ir::Expr::Constant(1))),
            selection:
                Some(ir::SelectionChoice {
                    player: ir::PlayerRef::AbilityController,
                    count: ir::Count::Exactly(ir::Expr::Constant(1)),
                }),
        },
    ] = removals.as_slice()
    else {
        return None;
    };
    (found == zone && objects == kind).then_some((filter, counter))
}

/// Two mana costs that one hybrid symbol states exactly (rule 107.4e): two
/// colours, or generic mana or one colour. Both alternatives may also tap the
/// source.
struct HybridChoice {
    cost: ManaCostExpr,
    taps_source: bool,
}

fn hybrid(lowering: &mut Lowering, options: &[ir::Cost]) -> Option<HybridChoice> {
    let [first, second] = options else {
        return None;
    };
    let read = |option: &ir::Cost| match option.parts.as_slice() {
        [ir::CostPart::Mana(symbols)] => <[ir::ManaSymbol; 1]>::try_from(symbols.clone())
            .ok()
            .map(|[symbol]| (symbol, false)),
        [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol]
        | [ir::CostPart::TapSymbol, ir::CostPart::Mana(symbols)] => {
            <[ir::ManaSymbol; 1]>::try_from(symbols.clone())
                .ok()
                .map(|[symbol]| (symbol, true))
        }
        _ => None,
    };
    let ((first, first_taps), (second, second_taps)) = (read(first)?, read(second)?);
    if first_taps != second_taps {
        return None;
    }
    let symbol = match (&first, &second) {
        (ir::ManaSymbol::Color(left), ir::ManaSymbol::Color(right)) => {
            let left = vocabulary::mana_kind(lowering, left).ok()?;
            let right = vocabulary::mana_kind(lowering, right).ok()?;
            if left == right || left == ManaKind::Colorless || right == ManaKind::Colorless {
                return None;
            }
            ManaSymbol::Hybrid(left, right)
        }
        (ir::ManaSymbol::Generic(amount), ir::ManaSymbol::Color(color))
        | (ir::ManaSymbol::Color(color), ir::ManaSymbol::Generic(amount)) => {
            let amount = u8::try_from(*amount).ok().filter(|amount| *amount > 0)?;
            ManaSymbol::GenericHybrid(amount, vocabulary::mana_kind(lowering, color).ok()?)
        }
        _ => return None,
    };
    Some(HybridChoice {
        cost: ManaCostExpr {
            symbols: vec![symbol],
        },
        taps_source: first_taps,
    })
}

/// An activated ability, split where its alternatives need different mana.
pub(super) fn activated(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    split(lowering, ability).unwrap_or_else(|| super::frame::lower_activated(lowering, ability))
}

/// The alternatives of a cost that is one choice, where one of them is mana
/// and no hybrid symbol states the choice.
fn mana_choice(lowering: &mut Lowering, cost: &ir::Cost) -> Option<Vec<ir::Cost>> {
    let [ir::CostPart::Choice(options)] = cost.parts.as_slice() else {
        return None;
    };
    let mana = |option: &ir::Cost| matches!(option.parts.as_slice(), [ir::CostPart::Mana(_)]);
    (options.iter().any(mana) && hybrid(lowering, options).is_none()).then(|| options.clone())
}

/// "{1}{R}, Remove a +1/+1 counter or a charge counter from a permanent you
/// control": where each alternative removes counters, no alternative kind
/// states the choice, so each is one activated ability with the whole cost.
fn removal_choice(cost: &ir::Cost) -> Option<Vec<ir::Cost>> {
    let removes = |option: &ir::Cost| {
        matches!(
            option.parts.as_slice(),
            [ir::CostPart::RemoveCounters { .. }]
        )
    };
    let (place, options) = cost.parts.iter().enumerate().find_map(|(place, part)| {
        if let ir::CostPart::Choice(options) = part
            && options.iter().all(removes)
            // One removal states both kinds of object.
            && owned_or_suspended(options).is_none()
        {
            Some((place, options))
        } else {
            None
        }
    })?;
    Some(
        options
            .iter()
            .map(|option| {
                let mut whole = cost.clone();
                whole.parts.splice(place..=place, option.parts.clone());
                whole
            })
            .collect(),
    )
}

/// "Pay {3} or discard a card": where an alternative is mana, the mana to pay
/// differs between the alternatives, so each is one activated ability with its
/// own total cost. The player chooses as the ability is announced either way
/// (rules 601.2b and 602.2b). A limit on activations counts both together,
/// which two abilities cannot, so such a limit keeps the choice whole. So does
/// a pair of mana costs that one hybrid symbol states.
fn split(lowering: &mut Lowering, ability: &ir::Ability) -> Option<Lowered<NodeAbility>> {
    let ir::Ability::Activated {
        origin,
        cost,
        limits,
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !matches!(
        origin,
        ir::ActivationOrigin::Ordinary | ir::ActivationOrigin::Equip
    ) || limits.once
        || limits.once_each_turn
        || limits.keyword.is_some()
    {
        return None;
    }
    // The two ways to forage choose different objects (rule 701.61a).
    let options = match super::forage::activation_costs(cost) {
        Some(ways) => ways,
        None => removal_choice(cost).or_else(|| mana_choice(lowering, cost))?,
    };
    let mut parts = Vec::new();
    for option in &options {
        let one = ir::Ability::Activated {
            origin: origin.clone(),
            cost: option.clone(),
            limits: limits.clone(),
            announcement: announcement.clone(),
            body: body.clone(),
        };
        match super::frame::lower_ability(lowering, &one) {
            Ok(lowered) => parts.push(group::part(lowered, group::PartRole::Printed)),
            Err(error) => return Some(Err(error)),
        }
    }
    Some(Ok(group::printed_parts(parts)))
}
