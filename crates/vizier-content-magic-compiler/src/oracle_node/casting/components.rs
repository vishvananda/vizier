//! The non-mana components of a spell's cost (rules 118.8, 118.9 and 601.2h).
//! Additional and alternative costs lower through this one list. Each chosen
//! object fills one slot, and `combinable` says which lists one payment fills.
//! Activation costs use the same rule.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{CostListAct, CostListPart, cost_list_parts_payable};

use crate::gather::Gather as _;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{cost, counted_cost, vocabulary};
use crate::{AdditionalCostExtension, AdditionalCostSpec, ManaColor, TargetSpecPredicate};

/// The bound of a payment that repeats a one-card component. It keeps the
/// recipient disclosure checks small.
const MAXIMUM_CARDS: i64 = 2;

/// `None` for a part that is not one of these components. The caller names the
/// refusal, or lowers the part with its own owner.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    part: &ir::CostPart,
) -> Lowered<Option<Vec<AdditionalCostSpec>>> {
    if let Some(amount) = counted_cost::part_amount(part) {
        return Ok(Some(vec![counted_cost::lower(
            lowering, part, amount, true,
        )?]));
    }
    Ok(match part {
        ir::CostPart::Sacrifice { objects, choose } => {
            Some(vec![sacrifice(lowering, part, objects, choose.as_ref())?])
        }
        ir::CostPart::Life(amount) => Some(vec![cost::lower_life(lowering, part, amount)?]),
        ir::CostPart::Discard {
            count,
            filter,
            random: false,
        } => discard(lowering, part, count, filter)?,
        // The engine picks the cards as the cost is paid (rule 601.2h).
        ir::CostPart::Discard {
            count,
            filter: filter @ ir::ObjectFilter::Any,
            random: true,
        } => Some(vec![cost::lower_discard(
            lowering, part, count, filter, true,
        )?]),
        // "Put a -1/-1 counter on a creature you control" is blight (rule
        // 701.68a).
        ir::CostPart::PutCounters(..)
            if let Some(amount) = crate::oracle_node::activation::blight_by_counters(part) =>
        {
            Some(vec![AdditionalCostSpec::Extension(
                AdditionalCostExtension::Blight(amount),
            )])
        }
        ir::CostPart::Energy(..) => Some(vec![cost::lower_energy(lowering, part)?]),
        // "Removing six +1/+1 counters from among creatures you control."
        ir::CostPart::RemoveCounters { removals } if cost::removes_from_chosen(removals) => {
            Some(vec![cost::chosen_removal(lowering, part, removals)?])
        }
        ir::CostPart::ExiledToGraveyard(set) => {
            Some(vec![cost::exiled_to_graveyard(lowering, part, set)?])
        }
        ir::CostPart::PlayerAction { player, body } => life_gain(lowering, part, player, body)?,
        ir::CostPart::EachPlayerAction { players, action } => others_gain_life(players, action),
        ir::CostPart::Move {
            selections,
            destination,
        } => Some(movement(lowering, part, selections, destination)?),
        ir::CostPart::ChangeTapState {
            selections,
            tapped: true,
            symbol: false,
        } => Some(vec![cost::tap_cost(lowering, part, selections, true)?]),
        ir::CostPart::Discard { random: true, .. }
        | ir::CostPart::ChangeTapState { .. }
        | ir::CostPart::ManaCostOf(..)
        | ir::CostPart::Choice(..)
        | ir::CostPart::RemoveCounters { .. }
        | ir::CostPart::Mana(..)
        | ir::CostPart::TapSymbol
        | ir::CostPart::Loyalty(..)
        | ir::CostPart::Draw { .. }
        | ir::CostPart::Mill { .. }
        | ir::CostPart::Constrained { .. }
        | ir::CostPart::Primitive { .. }
        | ir::CostPart::Reveal { .. }
        | ir::CostPart::Repeated { .. }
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
        | ir::CostPart::BeholdAndExile(..)
        | ir::CostPart::LifeEqualToOwnManaValue
        | ir::CostPart::ManaAnyNumberOfTimes(..)
        | ir::CostPart::ManaCostReduced { .. }
        | ir::CostPart::RevealChoice(..)
        | ir::CostPart::ManaXBounded { .. }
        | ir::CostPart::UnattachFrom { .. }
        | ir::CostPart::EnergyOneOrMore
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
    })
}

/// A fixed number of the payer's permanents. The shared sacrifice owner reads
/// the pool; "another", any number and tokens have no meaning for a spell
/// here.
fn sacrifice(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    objects: &ir::ObjectSet,
    choose: Option<&ir::Count>,
) -> Lowered<AdditionalCostSpec> {
    let lowered = cost::lower_sacrifice(lowering, part, objects, choose)?;
    if let AdditionalCostSpec::Sacrifice(predicate) = lowered {
        return Ok(AdditionalCostSpec::Sacrifice(as_subtypes(predicate)));
    }
    if let AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificeAnyNumber(predicate)) =
        lowered
    {
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificeAnyNumber(as_subtypes(predicate)),
        ));
    }
    if let AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificePermanents {
        predicate,
        count,
    }) = lowered
    {
        return Ok(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificePermanents {
                predicate: as_subtypes(predicate),
                count,
            },
        ));
    }
    Err(lowering.refuse(
        "CostPart",
        part,
        NodeCapability::Slot("additional casting sacrifice"),
    ))
}

fn as_subtypes(predicate: TargetSpecPredicate) -> TargetSpecPredicate {
    if let TargetSpecPredicate::PermanentSubtype(subtype) = predicate {
        TargetSpecPredicate::PermanentSubtypes(vec![subtype])
    } else {
        predicate
    }
}

/// "Have each other player gain 6 life". `None` is another action or set.
fn others_gain_life(
    players: &ir::PlayerSet,
    action: &ir::Operand,
) -> Option<Vec<AdditionalCostSpec>> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = action
    else {
        return None;
    };
    let [ir::Operand::Number(ir::Expr::Constant(amount))] = operands.as_slice() else {
        return None;
    };
    let amount = u16::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    let others = matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    );
    (others && family == "CostPlayerAction" && form == "GainLife").then(|| {
        vec![AdditionalCostSpec::Extension(
            AdditionalCostExtension::EachOtherPlayerGainsLife(amount),
        )]
    })
}

/// "You may have an opponent gain 3 life": the payer chooses the one player as
/// the cost is paid. `None` for another action of a player.
fn life_gain(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    player: &ir::PlayerRef,
    body: &ir::Program,
) -> Lowered<Option<Vec<AdditionalCostSpec>>> {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::GainLife {
                    players,
                    amount: ir::Expr::Constant(amount),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return Ok(None);
    };
    let one_opponent = |player: &ir::PlayerRef| {
        matches!(player, ir::PlayerRef::OneOf(set)
            if matches!(set.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
    };
    if !one_opponent(player)
        || !matches!(players, ir::PlayerSet::One(recipient) if one_opponent(recipient))
    {
        // `AdditionalCostDefinition::GainLife` names one recipient.
        return Err(lowering.refuse(
            "CostPart",
            part,
            NodeCapability::Engine("a life gain cost for other than one chosen opponent"),
        ));
    }
    if u32::try_from(*amount).is_err() || *amount <= 0 {
        return Ok(None);
    }
    Ok(Some(vec![AdditionalCostSpec::GainLife {
        recipient: TargetSpecPredicate::OpponentPlayer,
        amount: crate::NumberExpr::Constant(*amount),
    }]))
}

/// Chosen cards, one component each, or a fixed number of cards that one
/// filter describes.
fn discard(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    count: &ir::Expr,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<Vec<AdditionalCostSpec>>> {
    let ir::Expr::Constant(amount) = count else {
        return Ok(None);
    };
    if matches!(filter, ir::ObjectFilter::Any) {
        if !(1..=MAXIMUM_CARDS).contains(amount) {
            return Ok(None);
        }
        let card = AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardChosenCard);
        return Ok(Some((0..*amount).map(|_| card.clone()).collect()));
    }
    Ok(Some(vec![cost::lower_discard(
        lowering, part, count, filter, false,
    )?]))
}

fn movement(
    lowering: &mut Lowering,
    part: &ir::CostPart,
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Lowered<Vec<AdditionalCostSpec>> {
    if let Some((amount, color, mana_value_x)) = hand_exile(selections, destination) {
        let card = AdditionalCostSpec::Extension(AdditionalCostExtension::ExileCardFromHand {
            color,
            mana_value_x,
        });
        return Ok((0..amount).map(|_| card.clone()).collect());
    }
    if let Some(exile) = cost::casting_graveyard_exile(selections, destination) {
        return Ok(vec![exile]);
    }
    // A return to hand reads the shared object predicate, as activated costs
    // do.
    if matches!(destination, ir::MovementDestination::OwnersHand(_))
        && matches!(selections, [selection] if selection.choose.is_some())
    {
        return Ok(vec![cost::activation_move(
            lowering,
            part,
            selections,
            destination,
        )?]);
    }
    Ok(vec![cost::casting_move(
        lowering,
        part,
        selections,
        destination,
    )?])
}

/// "Exile a blue card from your hand", two of them, or any card (rule 406.2);
/// "with mana value X" fixes the announced X (rule 107.3a).
pub(in crate::oracle_node) fn hand_exile(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
) -> Option<(i64, Option<ManaColor>, bool)> {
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
                            zone: ir::EventZone::Hand,
                        },
                    kind: ir::ObjectKind::Card,
                    filter,
                },
        },
    ] = selections
    else {
        return None;
    };
    let count = Some(*count).filter(|count| (1..=MAXIMUM_CARDS).contains(count))?;
    let fixed =
        |color| vocabulary::fixed_color(color).filter(|color| *color != ManaColor::Colorless);
    if let ir::ObjectFilter::Any = filter {
        Some((count, None, false))
    } else if let ir::ObjectFilter::Color(color) = filter {
        Some((count, Some(fixed(color)?), false))
    } else if let ir::ObjectFilter::AllOf(filters) = filter
        && count == 1
    {
        // One X is one card's mana value.
        match filters.as_slice() {
            [
                ir::ObjectFilter::Color(color),
                ir::ObjectFilter::Property {
                    property: ir::Property::ManaValue,
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::Equal,
                            value: ir::Expr::AnnouncedX,
                        },
                },
            ] => Some((count, Some(fixed(color)?), true)),
            _ => None,
        }
    } else {
        None
    }
}

/// A list with a component that only a single-cost owner pays, or with two
/// takes of one resource.
pub(in crate::oracle_node) const UNPAYABLE_LIST: NodeCapability =
    NodeCapability::Engine("one payment for a cost list with this component");

/// Whether one payment can fill the list. A single component has its own
/// owner; a longer list follows the rule that the catalog and the engine share.
pub(in crate::oracle_node) fn combinable(costs: &[AdditionalCostSpec]) -> bool {
    costs.len() < 2
        || costs
            .iter()
            .map(list_part)
            .gather::<Option<Vec<_>>>()
            .is_some_and(|parts| cost_list_parts_payable(&parts))
}

/// Whether a resolution payment can take the parts. It has no single-cost
/// owners, so every part must join a list, alone or with others.
pub(in crate::oracle_node) fn payable_at_resolution(costs: &[AdditionalCostSpec]) -> bool {
    !costs.is_empty()
        && costs
            .iter()
            .map(list_part)
            .gather::<Option<Vec<_>>>()
            .is_some_and(|parts| cost_list_parts_payable(&parts))
}

/// What one component takes, as `cost_list_part` states it for the catalog.
fn list_part(cost: &AdditionalCostSpec) -> Option<CostListPart> {
    use AdditionalCostExtension as Extension;
    let objects = |count: u16, act| {
        Some(CostListPart::Objects {
            count: usize::from(count),
            act,
        })
    };
    match cost {
        AdditionalCostSpec::Sacrifice(_) => objects(1, CostListAct::Depart),
        AdditionalCostSpec::Exhaust(_) => objects(1, CostListAct::Stay),
        AdditionalCostSpec::Exile(predicate) => objects(
            1,
            if matches!(
                predicate,
                TargetSpecPredicate::SourceControllerZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    ..
                } | TargetSpecPredicate::SourceControllerZoneCardTypes {
                    zone: crate::AbilityZone::Graveyard,
                    ..
                } | TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    ..
                }
            ) {
                CostListAct::Graveyard
            } else {
                CostListAct::Depart
            },
        ),
        AdditionalCostSpec::PayLife(_) => Some(CostListPart::Life),
        AdditionalCostSpec::PutSourceCounters { .. } => Some(CostListPart::SourceCounterPlacement),
        AdditionalCostSpec::GainLife { .. }
        | AdditionalCostSpec::RemoveCounters { .. }
        | AdditionalCostSpec::RemoveSourceCounters { .. } => None,
        AdditionalCostSpec::Extension(extension) => match extension {
            Extension::Counted { each, .. } => list_part(each),
            Extension::PayPlayerCounters { .. } => Some(CostListPart::Energy),
            Extension::DiscardRandomCards(_) => Some(CostListPart::RandomDiscard),
            Extension::ExertSource => Some(CostListPart::Exert),
            Extension::ForecastReveal { .. } => Some(CostListPart::SourceReveal),
            Extension::Flash(_) | Extension::Waterbend(_) => Some(CostListPart::Mana),
            Extension::MoveLibraryTop { .. } => Some(CostListPart::LibraryTop),
            Extension::SacrificeAnotherPermanent(_)
            | Extension::SacrificeTokenSubtype(_)
            | Extension::SacrificeAttachedCreature => objects(1, CostListAct::Depart),
            Extension::SacrificePermanents { count, .. } => objects(*count, CostListAct::Depart),
            Extension::ReturnPermanentsToHand { count, .. } => {
                let crate::NumberExpr::Constant(count) = count else {
                    return None;
                };
                objects(u16::try_from(*count).ok()?, CostListAct::Depart)
            }
            Extension::Blight(_) | Extension::BlightX => objects(1, CostListAct::Stay),
            Extension::TapPermanentCount { count, .. } => objects(*count, CostListAct::Stay),
            Extension::DiscardChosenCard
            | Extension::DiscardCard { .. }
            | Extension::ExileCardFromHand { .. } => objects(1, CostListAct::Hand),
            Extension::DiscardPermanentsOfType { count, .. }
            | Extension::DiscardMatching { count, .. } => objects(*count, CostListAct::Hand),
            Extension::ExileCardsFromYourGraveyard { count, .. }
            | Extension::ExileTopColoredCardsFromYourGraveyard { count, .. } => {
                objects(*count, CostListAct::Graveyard)
            }
            Extension::ExileTopCardOfYourGraveyard
            | Extension::ExileTopTypedCardOfYourGraveyard(_) => {
                objects(1, CostListAct::Graveyard)
            }
            Extension::GraveyardCardsToLibraryBottom { count, source } => {
                if *source {
                    return None;
                }
                objects(*count, CostListAct::Graveyard)
            }
            Extension::PutOpponentExiledCardIntoGraveyard
            | Extension::PutExiledWithSourceIntoGraveyard { .. }
            // The cards stay, so no list states where they arrive.
            | Extension::RevealCardsFromHand { .. }
            | Extension::SacrificeGrantingObject
            | Extension::UnattachGrantingObject
            | Extension::TapGrantingObject
            | Extension::ExileGrantingObject
            | Extension::CollectEvidence(_)
            | Extension::Behold { .. }
            | Extension::CraftMaterials(_)
            | Extension::RevealSourceReturnUnblockedAttacker
            | Extension::SacrificePermanentWithManaValue { .. }
            | Extension::SacrificePermanentOrPayMana { .. }
            | Extension::SacrificePermanentOrPay { .. }
            | Extension::SacrificeAnyNumber(_)
            | Extension::ExileXCardsFromYourGraveyard
            | Extension::DiscardXCards(_)
            | Extension::ExileCardsFromSingleGraveyard { .. }
            | Extension::Alternatives { .. }
            | Extension::DiscardHand
            | Extension::EachOtherPlayerGainsLife(_)
            | Extension::RemoveCountersExact { .. }
            | Extension::RemoveAnyCounters { .. }
            | Extension::TapAttachedPermanent
            | Extension::UntapPermanentCount { .. }
            | Extension::TapCreaturesTotalPower { .. }
            | Extension::DiscardLastCardDrawnThisTurn
            | Extension::PutHandCardOnLibraryTop => None,
        },
    }
}
