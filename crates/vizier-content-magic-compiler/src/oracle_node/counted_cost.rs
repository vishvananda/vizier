//! A cost part whose number the payer or the game fixes: "sacrifice X
//! lands", "tap any number of untapped creatures you control", "remove all
//! charge counters". The part keeps the one-object form that its owner
//! lowers; `AdditionalCostExtension::Counted` adds the amount, and the payer
//! announces the number as X (rules 107.3a and 601.2b).
//!
//! Every payment of the ordinary counted form then pays it, and the number is
//! the record that the later text reads.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::CostAmount;

use super::casting::components::hand_exile;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{cost, filter, vocabulary};
use crate::{AdditionalCostExtension as Extension, AdditionalCostSpec, NumberExpr};

const TYPE: &str = "CostPart";

/// The one part of a cost whose number is announced as X, named as the later
/// text names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CountedPart {
    casting: bool,
    component: u32,
}

impl CountedPart {
    /// The additional cost of a spell, which its spell ability reads.
    pub(super) fn casting(ordinal: usize, abilities: &[ir::Ability]) -> Option<Self> {
        let [ir::Ability::Casting(rule), ir::Ability::Spell { .. }] = abilities else {
            return None;
        };
        if ordinal != 1 {
            return None;
        }
        match rule {
            ir::CastingRule::AdditionalCost {
                cost,
                optional,
                repetition: ir::CostRepetition::Once,
            } => {
                if !optional {
                    Self::of(cost, true)
                } else if is_any_number(cost) {
                    Some(Self::first(true))
                } else {
                    None
                }
            }
            ir::CastingRule::ReduceForEachPaid { cost, .. } => {
                (cost.parts.len() == 1 && !fixed_evidence(cost)).then(|| Self::first(true))
            }
            ir::CastingRule::AdditionalCost { .. }
            | ir::CastingRule::Permission { .. }
            | ir::CastingRule::AlternativeCost(..)
            | ir::CastingRule::AlternativeCostWithFlash(..)
            | ir::CastingRule::ReduceCost(..)
            | ir::CastingRule::Require(..)
            | ir::CastingRule::Flash { .. }
            | ir::CastingRule::ProhibitTargets { .. }
            | ir::CastingRule::RestrictMana { .. }
            | ir::CastingRule::SpendAsThoughAnyType
            | ir::CastingRule::If { .. }
            | ir::CastingRule::FlashWithRider(..)
            | ir::CastingRule::TaxPaidAsLife(..) => None,
        }
    }

    const fn first(casting: bool) -> Self {
        Self {
            casting,
            component: 0,
        }
    }

    pub(super) fn activation(cost: &ir::Cost) -> Option<Self> {
        Self::of(cost, false)
    }

    fn of(cost: &ir::Cost, casting: bool) -> Option<Self> {
        let mut counted = cost
            .parts
            .iter()
            .enumerate()
            .filter(|(_, part)| part_amount(part).is_some());
        let (component, _) = counted.next()?;
        if counted.next().is_some() {
            return None;
        }
        Some(Self {
            casting,
            component: u32::try_from(component).ok()?,
        })
    }

    /// Whether the payment and the path name this part.
    pub(super) fn named(self, payment: &ir::PaymentRef, component: &[u32]) -> bool {
        let paid_here = if self.casting {
            matches!(payment, ir::PaymentRef::Casting { ability: 0 })
        } else {
            matches!(payment, ir::PaymentRef::Activation)
        };
        paid_here && component == [self.component]
    }
}

/// The number that a count states, when no constant fixes it. An absent count
/// takes every member of the pool.
fn amount(choose: Option<&ir::Count>) -> Option<CostAmount> {
    let bound = |value: &ir::Expr| {
        if let ir::Expr::Constant(value) = value {
            u16::try_from(*value).ok()
        } else {
            None
        }
    };
    let Some(choose) = choose else {
        return Some(CostAmount::All);
    };
    match choose {
        ir::Count::Exactly(ir::Expr::AnnouncedX) => Some(CostAmount::ChosenX),
        ir::Count::AnyNumber => Some(CostAmount::Chosen {
            least: 0,
            most: None,
        }),
        ir::Count::AtLeast(least) => Some(CostAmount::Chosen {
            least: bound(least)?,
            most: None,
        }),
        ir::Count::UpTo(most) => Some(CostAmount::Chosen {
            least: 0,
            most: Some(bound(most)?).filter(|most| *most > 0).map(Some)?,
        }),
        ir::Count::Between { minimum, maximum } => {
            let least = bound(minimum)?;
            let most = bound(maximum).filter(|most| *most >= least && *most > 0)?;
            Some(CostAmount::Chosen {
                least,
                most: Some(most),
            })
        }
        // A constant is a printed count. A cost is never paid as far as
        // possible (rule 118.3), and no cost is counted for each player.
        // "All" states what a search finds.
        ir::Count::Exactly(_)
        | ir::Count::AsManyAsCan(_)
        | ir::Count::PerPlayer { .. }
        | ir::Count::All => None,
    }
}

/// "Pay half your life, rounded up."
fn half_life(life: &ir::Expr) -> bool {
    matches!(
        life,
        ir::Expr::Divide {
            numerator,
            denominator,
            rounding: ir::Rounding::Up,
        } if matches!(
            numerator.as_ref(),
            ir::Expr::PlayerNumber {
                player: ir::PlayerRef::AbilityController,
                number: ir::PlayerNumber::Life,
            }
        ) && matches!(denominator.as_ref(), ir::Expr::Constant(2))
    )
}

/// Whether the part is a reveal of X cards, with X announced.
pub(super) fn reveals_announced(part: &AdditionalCostSpec) -> bool {
    matches!(
        part,
        AdditionalCostSpec::Extension(Extension::Counted {
            each,
            amount: CostAmount::ChosenX,
            ..
        }) if matches!(each.as_ref(), AdditionalCostSpec::Extension(Extension::RevealCardsFromHand { .. }))
    )
}

/// Whether the activator announces how many times the part is paid, as X
/// (rule 107.3a).
pub(super) fn counts_announced(part: &AdditionalCostSpec) -> bool {
    matches!(
        part,
        AdditionalCostSpec::Extension(Extension::Counted {
            amount: CostAmount::ChosenX,
            ..
        })
    )
}

/// The number of a part that this owner lowers, or `None` for another part.
pub(super) fn part_amount(part: &ir::CostPart) -> Option<CostAmount> {
    match part {
        // `SacrificeAnyNumber` keeps "any number", with the paid set that its
        // body reads.
        ir::CostPart::Sacrifice {
            objects: ir::ObjectSet::Zone { .. },
            choose,
        } if !matches!(choose, Some(ir::Count::AnyNumber)) => amount(choose.as_ref()),
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            ..
        }
        | ir::CostPart::Move { selections, .. } => {
            let [selection] = selections.as_slice() else {
                return None;
            };
            amount(Some(selection.choose.as_ref()?))
        }
        ir::CostPart::RemoveCounters { removals } => {
            if let [removal] = removals.as_slice()
                && matches!(removal.amount, ir::CounterAmount::All)
            {
                Some(CostAmount::All)
            } else {
                matches!(removals.as_slice(), [removal] if among_announced(&removal.amount))
                    .then_some(CostAmount::ChosenX)
            }
        }
        ir::CostPart::Life(life) => half_life(life).then_some(CostAmount::HalfLife),
        // "Pay X {E}" (rule 107.14), and "Discard X cards at random": the
        // game takes the cards (rule 701.9b). A filter on them would need a
        // choice.
        ir::CostPart::Energy(ir::Expr::AnnouncedX)
        | ir::CostPart::Discard {
            count: ir::Expr::AnnouncedX,
            filter: ir::ObjectFilter::Any,
            random: true,
        } => Some(CostAmount::ChosenX),
        ir::CostPart::Reveal {
            count,
            random: false,
            ..
        } => amount(Some(count)),
        ir::CostPart::Sacrifice { .. }
        | ir::CostPart::ChangeTapState { .. }
        | ir::CostPart::ManaCostOf(..)
        | ir::CostPart::Choice(..)
        | ir::CostPart::Mana(..)
        | ir::CostPart::TapSymbol
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Discard { .. }
        | ir::CostPart::Draw { .. }
        | ir::CostPart::Mill { .. }
        | ir::CostPart::Constrained { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Reveal { .. }
        | ir::CostPart::Repeated { .. }
        | ir::CostPart::PlayerAction { .. }
        | ir::CostPart::Energy(..)
        | ir::CostPart::ManaWithX { .. }
        | ir::CostPart::Waterbend(..)
        | ir::CostPart::PutCounters(..)
        | ir::CostPart::Teamwork(..)
        | ir::CostPart::Keyword { .. }
        | ir::CostPart::DiscardHand
        | ir::CostPart::Exert(..)
        | ir::CostPart::Unattach(..)
        | ir::CostPart::Unspecialize(..)
        | ir::CostPart::Behold { .. }
        | ir::CostPart::RevealTop(..)
        | ir::CostPart::ExiledToGraveyard(..)
        | ir::CostPart::BeholdAndExile(..)
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::ManaAnyNumberOfTimes(..)
        | ir::CostPart::ManaCostReduced { .. }
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::UnattachFrom { .. }
        | ir::CostPart::EnergyOneOrMore
        | ir::CostPart::EachPlayerAction { .. }
        | ir::CostPart::ManaReducedForEach { .. }
        | ir::CostPart::ObjectAction { .. }
        | ir::CostPart::ManaFromTreasure(..)
        | ir::CostPart::ShuffleFromHand
        | ir::CostPart::PlayFromTop(..)
        | ir::CostPart::SinglePlayersCards(..)
        | ir::CostPart::MoveCounters { .. }
        | ir::CostPart::WaterbendX { .. }
        | ir::CostPart::SpendPrintedResource { .. }
        | ir::CostPart::EnergyEqualToOwnManaValue => None,
    }
}

/// Lower one counted part. `casting` says that a spell pays it, whose card is
/// never one of the cards that it takes.
pub(super) fn lower(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    amount: CostAmount,
    casting: bool,
) -> Lowered<AdditionalCostSpec> {
    let one = ir::Count::Exactly(ir::Expr::Constant(1));
    let each = match part {
        ir::CostPart::Sacrifice {
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter,
                },
            choose: _,
        } => {
            // "Another" reads the source's identity (201.5).
            let reads = filter::Reads {
                source: true,
                names: true,
                ..filter::Reads::default()
            };
            let predicate =
                cost::object_predicate(lowering, filter, reads, "sacrifice cost predicate")?;
            Extension::SacrificePermanents {
                predicate,
                count: 1,
            }
        }
        ir::CostPart::ChangeTapState {
            selections, tapped, ..
        } => {
            let [selection] = selections.as_slice() else {
                return Err(unstated(lowering, part));
            };
            let selections = [ir::CostObjectSelection {
                choose: Some(one),
                objects: selection.objects.clone(),
            }];
            let payment = cost::tap_cost(lowering, part, &selections, *tapped)?;
            match payment {
                AdditionalCostSpec::Exhaust(predicate)
                | AdditionalCostSpec::Extension(Extension::TapPermanentCount {
                    predicate, ..
                }) => Extension::TapPermanentCount {
                    count: 1,
                    predicate,
                },
                AdditionalCostSpec::Sacrifice(_)
                | AdditionalCostSpec::Exile(_)
                | AdditionalCostSpec::PayLife(_)
                | AdditionalCostSpec::GainLife { .. }
                | AdditionalCostSpec::RemoveCounters { .. }
                | AdditionalCostSpec::RemoveSourceCounters { .. }
                | AdditionalCostSpec::PutSourceCounters { .. }
                | AdditionalCostSpec::Extension(_) => return Err(unstated(lowering, part)),
            }
        }
        ir::CostPart::Move {
            selections,
            destination,
        } => {
            let [selection] = selections.as_slice() else {
                return Err(unstated(lowering, part));
            };
            let selections = [ir::CostObjectSelection {
                choose: Some(one),
                objects: selection.objects.clone(),
            }];
            if let Some(exile) = cost::graveyard_exile_each(&selections, destination, casting) {
                exile
            } else if let Some((1, color, false)) = hand_exile(&selections, destination) {
                Extension::ExileCardFromHand {
                    color,
                    mana_value_x: false,
                }
            } else if matches!(destination, ir::MovementDestination::OwnersHand(_)) {
                let payment = cost::activation_move(lowering, part, &selections, destination)?;
                let AdditionalCostSpec::Extension(Extension::ReturnPermanentsToHand {
                    predicate,
                    count: _,
                }) = payment
                else {
                    return Err(unstated(lowering, part));
                };
                Extension::ReturnPermanentsToHand {
                    predicate,
                    count: NumberExpr::Constant(1),
                }
            } else {
                return Err(unstated(lowering, part));
            }
        }
        ir::CostPart::RemoveCounters { removals } => {
            if amount == CostAmount::ChosenX {
                return counters_among(lowering, part, removals);
            }
            return every_counter(lowering, part, removals, amount);
        }
        ir::CostPart::Reveal {
            filter,
            random: false,
            ..
        } => {
            let Some(card) = cost::revealed_card(filter) else {
                return Err(unstated(lowering, part));
            };
            Extension::RevealCardsFromHand { card, count: 1 }
        }
        ir::CostPart::Energy(ir::Expr::AnnouncedX) => Extension::PayPlayerCounters {
            counter: crate::CounterKind::Energy,
            count: 1,
        },
        ir::CostPart::Discard {
            filter: ir::ObjectFilter::Any,
            random: true,
            ..
        } => Extension::DiscardRandomCards(1),
        ir::CostPart::Life(life) if half_life(life) => {
            return Ok(wrap(
                AdditionalCostSpec::PayLife(NumberExpr::Constant(1)),
                amount,
            ));
        }
        ir::CostPart::Sacrifice { .. }
        | ir::CostPart::ManaCostOf(..)
        | ir::CostPart::Choice(..)
        | ir::CostPart::Mana(..)
        | ir::CostPart::TapSymbol
        | ir::CostPart::Life(..)
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Discard { .. }
        | ir::CostPart::Draw { .. }
        | ir::CostPart::Mill { .. }
        | ir::CostPart::Constrained { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Reveal { .. }
        | ir::CostPart::Repeated { .. }
        | ir::CostPart::PlayerAction { .. }
        | ir::CostPart::Energy(..)
        | ir::CostPart::ManaWithX { .. }
        | ir::CostPart::Waterbend(..)
        | ir::CostPart::PutCounters(..)
        | ir::CostPart::Teamwork(..)
        | ir::CostPart::Keyword { .. }
        | ir::CostPart::DiscardHand
        | ir::CostPart::Exert(..)
        | ir::CostPart::Unattach(..)
        | ir::CostPart::Unspecialize(..)
        | ir::CostPart::Behold { .. }
        | ir::CostPart::RevealTop(..)
        | ir::CostPart::ExiledToGraveyard(..)
        | ir::CostPart::BeholdAndExile(..)
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::ManaAnyNumberOfTimes(..)
        | ir::CostPart::ManaCostReduced { .. }
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::UnattachFrom { .. }
        | ir::CostPart::EnergyOneOrMore
        | ir::CostPart::EachPlayerAction { .. }
        | ir::CostPart::ManaReducedForEach { .. }
        | ir::CostPart::ObjectAction { .. }
        | ir::CostPart::ManaFromTreasure(..)
        | ir::CostPart::ShuffleFromHand
        | ir::CostPart::PlayFromTop(..)
        | ir::CostPart::SinglePlayersCards(..)
        | ir::CostPart::MoveCounters { .. }
        | ir::CostPart::WaterbendX { .. }
        | ir::CostPart::SpendPrintedResource { .. }
        | ir::CostPart::EnergyEqualToOwnManaValue => return Err(unstated(lowering, part)),
    };
    Ok(wrap(AdditionalCostSpec::Extension(each), amount))
}

/// Evidence is a single payment of a total mana value (rule 701.59).
/// Its election cannot stand in for the number of objects exiled.
pub(super) fn fixed_evidence(cost: &ir::Cost) -> bool {
    matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Keyword {
            action: ir::CostKeyword::CollectEvidence,
            amount: Some(ir::Expr::Constant(_)),
        }]
    )
}

/// "You may sacrifice any number of creatures", with the mana that each one
/// takes off: an optional additional cost of one object that the payer pays
/// any number of times (rules 118.8 and 601.2b).
pub(super) fn any_number(
    lowering: &mut Lowering,
    printed: &ir::Cost,
    reduces: u16,
) -> Lowered<Vec<AdditionalCostSpec>> {
    let [part] = printed.parts.as_slice() else {
        return Err(lowering.refuse(
            "Cost",
            printed,
            NodeCapability::Engine("an optional cost of several parts that are paid together"),
        ));
    };
    // The amount below replaces the printed count, which must therefore be
    // one object.
    let stated = |count: Option<&ir::Count>| {
        matches!(
            count,
            None | Some(
                ir::Count::Exactly(ir::Expr::Constant(1))
                    | ir::Count::AnyNumber
                    | ir::Count::AtLeast(ir::Expr::Constant(1))
            )
        )
    };
    let single = if let ir::CostPart::Sacrifice { choose, .. } = part {
        stated(choose.as_ref())
    } else if let ir::CostPart::ChangeTapState { selections, .. }
    | ir::CostPart::Move { selections, .. } = part
    {
        matches!(selections.as_slice(), [selection] if stated(selection.choose.as_ref()))
    } else {
        false
    };
    if !single {
        return Err(lowering.refuse(
            TYPE,
            part,
            NodeCapability::Engine("an optional cost of this part paid any number of times"),
        ));
    }
    // The {X} of the mana cost is another number than this one.
    let amount = if lowering.mana_x {
        CostAmount::AnyNumberBesideX
    } else {
        CostAmount::Chosen {
            least: 0,
            most: None,
        }
    };
    let mut cost = lower(lowering, part, amount, true)?;
    if let AdditionalCostSpec::Extension(Extension::Counted { reduces: each, .. }) = &mut cost {
        *each = reduces;
    }
    Ok(vec![cost])
}

/// Whether "any number" states the count of an optional cost. A count of one
/// is a payment that the later text reads as made or not made.
pub(super) fn is_any_number(printed: &ir::Cost) -> bool {
    matches!(
        printed.parts.as_slice(),
        [ir::CostPart::Sacrifice {
            choose: Some(ir::Count::AnyNumber | ir::Count::AtLeast(ir::Expr::Constant(1))),
            ..
        }]
    )
}

/// The generic mana that one payment takes off the total cost.
pub(super) fn generic_reduction(reductions: &[ir::ManaReduction]) -> Option<u16> {
    let [
        ir::ManaReduction {
            color: None,
            amount: ir::Expr::Constant(amount),
        },
    ] = reductions
    else {
        return None;
    };
    u16::try_from(*amount).ok().filter(|amount| *amount > 0)
}

fn wrap(each: AdditionalCostSpec, amount: CostAmount) -> AdditionalCostSpec {
    AdditionalCostSpec::Extension(Extension::Counted {
        each: Box::new(each),
        amount,
        reduces: 0,
    })
}

/// "Remove all charge counters from this artifact": the source loses every
/// counter of the kind, which can be none.
fn every_counter(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    removals: &[ir::CounterRemoval],
    amount: CostAmount,
) -> Lowered<AdditionalCostSpec> {
    let [
        ir::CounterRemoval {
            player: ir::PlayerRef::AbilityController,
            recipients: ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            kind: Some(kind),
            amount: ir::CounterAmount::All,
            selection: None,
        },
    ] = removals
    else {
        return Err(lowering.refuse(
            TYPE,
            part,
            NodeCapability::Engine("every counter of several kinds or of other objects"),
        ));
    };
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    Ok(wrap(
        AdditionalCostSpec::RemoveSourceCounters {
            counter,
            count: NumberExpr::Constant(1),
        },
        amount,
    ))
}

/// "Remove X +1/+1 counters from among creatures you control."
fn among_announced(amount: &ir::CounterAmount) -> bool {
    matches!(
        amount,
        ir::CounterAmount::AmongThem(ir::Count::Exactly(ir::Expr::AnnouncedX))
    )
}

/// X counters of a kind from among the payer's permanents: the form for one
/// counter, taken X times with one choice for each.
fn counters_among(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    removals: &[ir::CounterRemoval],
) -> Lowered<AdditionalCostSpec> {
    let [removal] = removals else {
        return Err(unstated(lowering, part));
    };
    let mut one = removal.clone();
    one.amount = ir::CounterAmount::AmongThem(ir::Count::Exactly(ir::Expr::Constant(1)));
    let each = cost::chosen_removal(lowering, part, &[one])?;
    let AdditionalCostSpec::Extension(Extension::RemoveCountersExact { .. }) = each else {
        // A removal of no stated kind also asks for each kind.
        return Err(unstated(lowering, part));
    };
    Ok(wrap(each, CostAmount::ChosenX))
}

fn unstated(lowering: &mut Lowering, part: &ir::CostPart) -> super::context::Refused {
    lowering.refuse(
        TYPE,
        part,
        NodeCapability::Engine("a counted cost of this object pool"),
    )
}

/// Whether the number of the part is the announced X, so that the cost reads
/// X: a counted part, or "pay X life".
pub(super) const fn reads_x(cost: &AdditionalCostSpec) -> bool {
    matches!(
        cost,
        AdditionalCostSpec::Extension(Extension::Counted { .. })
            | AdditionalCostSpec::PayLife(NumberExpr::Variable(_))
    )
}

/// One X is announced for a whole cost. A second counted part, or a number
/// that the payer does not state as the printed X beside an {X} of the mana
/// cost, would give X two meanings.
pub(super) fn conflicts(costs: &[AdditionalCostSpec], mana_x: bool) -> bool {
    let mut counted = costs.iter().filter_map(|cost| {
        if let AdditionalCostSpec::Extension(Extension::Counted { amount, .. }) = cost {
            Some(*amount)
        } else {
            None
        }
    });
    let Some(first) = counted.next() else {
        return false;
    };
    counted.next().is_some()
        || mana_x && !matches!(first, CostAmount::ChosenX | CostAmount::AnyNumberBesideX)
        || costs.iter().any(|cost| {
            matches!(
                cost,
                AdditionalCostSpec::PayLife(NumberExpr::Variable(_))
                    | AdditionalCostSpec::RemoveSourceCounters { .. }
                    | AdditionalCostSpec::Extension(
                        Extension::DiscardXCards(_) | Extension::ExileXCardsFromYourGraveyard
                    )
            ) && first != CostAmount::ChosenX
        })
}
