//! Object inputs retained when casting a spell or activating an ability.
//! Payment supplies the original object, including its last known
//! characteristics (rules 601.2h, 602.2b and 608.2h).

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{Register, ValueType};

use super::activation::NodeActivation;
use super::bindings::Scope;
use crate::{ActivationSourceDisposition, AdditionalCostSpec, PermanentType, TargetSpecPredicate};

/// Only a single obligatory choice can supply the first ordered object.
/// Component numbers refer to the printed cost, before mana and tap
/// symbols are separated from the other costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PaidObject {
    Activation(u32),
    /// The unique chosen permanent returned by an activation cost.
    ReturnedActivation(u32),
    SacrificeSet {
        source: u32,
        chosen: u32,
    },
    AttachedTap(u32),
    Casting,
    /// One permanent sacrificed as the face's first additional casting cost.
    CastingSacrifice,
    /// One controlled creature exiled as the named casting cost.
    CastingExileCreature(u32),
    ExiledCard(u32),
    /// The card that the activation cost exiled from the hand, by the part of
    /// the cost. Only a comparison reads it, as it was paid.
    HandCard(u32),
    Discard(u32),
    /// A singleton random discard supplies a set of public results. A hidden
    /// destination can leave the card's characteristics undefined (701.9c).
    RandomDiscard(u32),
    /// One object that a cost chooses and that only a characteristic read
    /// consumes: tapped, discarded by card type, or exiled from a graveyard.
    /// Other body forms treat the ability as they would with no paid object.
    ValueOnly(u32),
    /// One card exiled from the caster's graveyard as the casting cost.
    CastingExiledCard,
    /// The one card that the casting cost revealed. It stays in the hand
    /// until something moves it (rule 701.20a).
    CastingRevealed,
    /// The one object that a cost with two forms showed: a permanent that the
    /// caster chose, or a card that the caster revealed or chose.
    CastingWitness,
    /// The one object of a casting cost whose declaration is not the first
    /// ability of the face.
    CastingAt(u32),
    /// One permanent sacrificed as a casting cost whose declaration is not
    /// the first ability of the face.
    CastingSacrificeAt(u32),
    /// Every object that one part of a cost took. The stack object records
    /// them all, and a body reads the whole set.
    Set {
        /// The face ordinal of a casting cost declaration, or `None` for an
        /// activation.
        declaration: Option<u32>,
        component: u32,
        /// The part of the same cost that sacrifices the source.
        source: Option<u32>,
    },
}

impl PaidObject {
    pub(super) fn activated(activation: &NodeActivation, cost: &ir::Cost) -> Option<Self> {
        if activation.source_disposition == ActivationSourceDisposition::Sacrifice
            && matches!(activation.additional_costs.as_slice(), [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAnyNumber(TargetSpecPredicate::SourceControllerPermanentTypes(types))
            )] if types == &[PermanentType::Creature])
        {
            let source = cost.parts.iter().position(|part| {
                matches!(
                    part,
                    ir::CostPart::Sacrifice {
                        objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                        choose: None
                    }
                )
            })?;
            let chosen = cost.parts.iter().position(|part| {
                matches!(
                    part,
                    ir::CostPart::Sacrifice {
                        choose: Some(ir::Count::AnyNumber),
                        ..
                    }
                )
            })?;
            return Some(Self::SacrificeSet {
                source: u32::try_from(source).ok()?,
                chosen: u32::try_from(chosen).ok()?,
            });
        }
        if let Some(set) = activation_set(activation, cost) {
            return Some(set);
        }
        if activation.source_disposition != ActivationSourceDisposition::None {
            return None;
        }
        // A life payment takes no object, so it hides no other choice.
        let additional_costs = activation
            .additional_costs
            .iter()
            .filter(|cost| !matches!(cost, AdditionalCostSpec::PayLife(_)))
            .collect::<Vec<_>>();
        if matches!(
            additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapAttachedPermanent
            )]
        ) {
            let index = cost.parts.iter().position(|part| {
                matches!(
                    part,
                    ir::CostPart::ChangeTapState {
                        tapped: true,
                        symbol: false,
                        ..
                    }
                )
            })?;
            return Some(Self::AttachedTap(u32::try_from(index).ok()?));
        }
        if matches!(
            additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardChosenCard
            )]
        ) {
            let index = cost
                .parts
                .iter()
                .position(|part| matches!(part, ir::CostPart::Discard { .. }))?;
            return Some(Self::Discard(u32::try_from(index).ok()?));
        }
        if matches!(
            activation.additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::DiscardRandomCards(1)
            )]
        ) {
            return sole_object_part(cost, |part| {
                matches!(
                    part,
                    ir::CostPart::Discard {
                        count: ir::Expr::Constant(1),
                        filter: ir::ObjectFilter::Any,
                        random: true,
                    }
                )
            })
            .map(Self::RandomDiscard);
        }
        // A card exiled to pay a cost is read in its new zone. The
        // performed move and the original sacrifice input are distinct.
        if matches!(additional_costs.as_slice(), [
            AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerZoneCards{
                zone: crate::AbilityZone::Graveyard, card_types
            })
        ] if card_types == &[PermanentType::Creature])
        {
            // Mana and the tap symbol take no object, so the one move is
            // the part that exiled the card.
            let mut moves = cost
                .parts
                .iter()
                .enumerate()
                .filter(|(_, part)| matches!(part, ir::CostPart::Move { .. }));
            let (index, _) = moves.next()?;
            if moves.next().is_none() {
                return Some(Self::ExiledCard(u32::try_from(index).ok()?));
            }
        }
        // The card of a nontoken permanent that the cost exiled is read in
        // exile, as a card from a graveyard is.
        if matches!(
            additional_costs.as_slice(),
            [AdditionalCostSpec::Exile(
                TargetSpecPredicate::ObjectMatching { .. }
            )]
        ) && let Some(index) = sole_object_part(cost, exiled_nontoken_permanent)
        {
            return Some(Self::ExiledCard(index));
        }
        // The planner locks this one selected permanent to its pre-move
        // last-known reference. Other object-taking parts would make the
        // ordered input ambiguous, so require the printed cost as well.
        if matches!(
            activation.additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::ReturnPermanentsToHand {
                    count: crate::NumberExpr::Constant(1),
                    ..
                }
            )]
        ) && let Some(index) = sole_object_part(cost, returned_permanent_part)
        {
            return Some(Self::ReturnedActivation(index));
        }
        if let Some(index) = hand_card(activation, cost) {
            return Some(Self::HandCard(index));
        }
        if let Some(index) = value_only(activation, cost) {
            return Some(Self::ValueOnly(index));
        }
        if matches!(
            additional_costs.as_slice(),
            [AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::SacrificeAttachedCreature
            )]
        ) {
            let index = cost
                .parts
                .iter()
                .position(|part| matches!(part, ir::CostPart::Sacrifice { .. }))?;
            return Some(Self::Activation(u32::try_from(index).ok()?));
        }
        // The cost already owns eligibility (including subtype, color and
        // exclusion of the source). Either singleton locks the same one
        // last-known object. Do not recompile its predicate for the read.
        if !matches!(
            additional_costs.as_slice(),
            [AdditionalCostSpec::Sacrifice(_)
                | AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::SacrificeAnotherPermanent(_)
                )]
        ) {
            return None;
        }
        let mut sacrifices = cost
            .parts
            .iter()
            .enumerate()
            .filter(|(_, part)| matches!(part, ir::CostPart::Sacrifice { .. }));
        let (
            index,
            ir::CostPart::Sacrifice {
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
                ..
            },
        ) = sacrifices.next()?
        else {
            return None;
        };
        if sacrifices.next().is_some() {
            return None;
        }
        Some(Self::Activation(u32::try_from(index).ok()?))
    }

    /// The face's one mandatory additional cost supplies the spell (rules
    /// 601.2h and 608.2h). A cost that takes exactly one chosen object gives
    /// it, and a cost part that takes a set gives the set.
    pub(super) fn casting(ordinal: usize, abilities: &[ir::Ability]) -> Option<Self> {
        let (declaration, cost) = mandatory_cost(ordinal, abilities)?;
        let one = |count: &ir::Expr| matches!(count, ir::Expr::Constant(1));
        if let Some(component) = sole_object_part(cost, |part| {
            sacrificed_set(part)
                || matches!(part, ir::CostPart::Discard { count, random: false, .. } if !one(count))
        }) {
            return Some(Self::Set {
                declaration: Some(declaration),
                component,
                source: None,
            });
        }
        if declaration == 0
            && let [
                ir::CostPart::Move {
                    selections,
                    destination,
                },
            ] = cost.parts.as_slice()
            && matches!(
                super::cost::casting_graveyard_exile(selections, destination),
                Some(AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::ExileCardsFromYourGraveyard { count: 1, .. }
                ))
            )
        {
            return Some(Self::CastingExiledCard);
        }
        if declaration == 0
            && let [
                ir::CostPart::Reveal {
                    count: ir::Count::Exactly(count),
                    filter,
                    random: false,
                },
            ] = cost.parts.as_slice()
            && one(count)
            && super::cost::revealed_card(filter).is_some()
        {
            return Some(Self::CastingRevealed);
        }
        let (chosen, sacrifice) = match cost.parts.as_slice() {
            [
                ir::CostPart::Sacrifice {
                    objects:
                        ir::ObjectSet::Zone {
                            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                            kind: ir::ObjectKind::Permanent,
                            ..
                        },
                    choose: Some(ir::Count::Exactly(count)),
                },
            ] => (one(count), true),
            [
                ir::CostPart::Discard {
                    count,
                    random: false,
                    ..
                },
            ] => (one(count), false),
            // The tapped creature stays on the battlefield.
            [
                ir::CostPart::ChangeTapState {
                    selections,
                    tapped: true,
                    symbol: false,
                },
            ] => (
                matches!(
                    selections.as_slice(),
                    [ir::CostObjectSelection {
                        choose: Some(ir::Count::Exactly(count)),
                        ..
                    }] if one(count)
                ),
                false,
            ),
            _ => (false, false),
        };
        let paid = match (declaration, sacrifice) {
            (0, true) => Self::CastingSacrifice,
            (0, false) => Self::Casting,
            (_, true) => Self::CastingSacrificeAt(declaration),
            (_, false) => Self::CastingAt(declaration),
        };
        chosen.then_some(paid)
    }
}

/// The ability beneath its zones, label and reminder text.
fn unscoped(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::Scoped { ability: inner, .. }
    | ir::Ability::WithPresentation { ability: inner, .. } = ability
    {
        ability = inner;
    }
    ability
}

/// The one mandatory additional cost of a face, with its ordinal, for the
/// spell at `ordinal`. No other ability of the face can add an object to the
/// cast, so the ordered choices of the spell are those of this cost.
fn mandatory_cost(ordinal: usize, abilities: &[ir::Ability]) -> Option<(u32, &ir::Cost)> {
    if !matches!(unscoped(abilities.get(ordinal)?), ir::Ability::Spell { .. }) {
        return None;
    }
    let mut found = None;
    for (index, ability) in abilities.iter().enumerate() {
        if index == ordinal {
            continue;
        }
        let ability = unscoped(ability);
        if let ir::Ability::Casting(ir::CastingRule::AdditionalCost {
            cost,
            optional: false,
            repetition: ir::CostRepetition::Once,
        }) = ability
        {
            if found.is_some() {
                return None;
            }
            found = Some((u32::try_from(index).ok()?, cost));
        } else if !pays_no_object(ability) {
            return None;
        }
    }
    found
}

/// A keyword or casting rule that adds mana or nothing to the cost.
fn pays_no_object(ability: &ir::Ability) -> bool {
    let mana = |cost: &ir::Cost| {
        cost.parts
            .iter()
            .all(|part| matches!(part, ir::CostPart::Mana(_) | ir::CostPart::Life(_)))
    };
    if let ir::Ability::Mechanic { cost, .. } = ability {
        cost.as_ref().is_none_or(mana)
    } else if let ir::Ability::Casting(ir::CastingRule::Permission { cost, .. }) = ability {
        mana(cost)
    } else {
        matches!(
            ability,
            ir::Ability::Keyword(_) | ir::Ability::Casting(ir::CastingRule::ReduceCost(_))
        )
    }
}

/// A part that takes nothing that a body can read.
fn takes_no_object(part: &ir::CostPart) -> bool {
    matches!(
        part,
        ir::CostPart::Mana(_) | ir::CostPart::TapSymbol | ir::CostPart::Life(_)
    )
}

/// The component of the part that takes the objects, when every other part
/// takes none.
/// "Exile another nontoken creature you control": a token would cease to
/// exist in exile (rule 111.7), and no card would be there to read.
fn exiled_nontoken_permanent(part: &ir::CostPart) -> bool {
    let ir::CostPart::Move {
        selections,
        destination: ir::MovementDestination::Exile { .. },
    } = part
    else {
        return false;
    };
    let [selection] = selections.as_slice() else {
        return false;
    };
    let Some(ir::ObjectFilter::AllOf(parts)) = selection.objects.battlefield_filter() else {
        return false;
    };
    parts.iter().any(|part| {
        matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::Token))
    })
}

fn sole_object_part(cost: &ir::Cost, takes: impl Fn(&ir::CostPart) -> bool) -> Option<u32> {
    let mut found = None;
    for (index, part) in cost.parts.iter().enumerate() {
        if takes(part) {
            if found.is_some() {
                return None;
            }
            found = Some(u32::try_from(index).ok()?);
        } else if !takes_no_object(part) {
            return None;
        }
    }
    found
}

/// A single chosen battlefield permanent returned without arrival modifiers.
fn returned_permanent_part(part: &ir::CostPart) -> bool {
    matches!(part, ir::CostPart::Move {
        selections,
        destination: ir::MovementDestination::OwnersHand(arrival),
    } if arrival.states.is_empty() && arrival.counters.is_empty()
        && matches!(selections.as_slice(), [ir::CostObjectSelection {
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent, ..
            },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        }]))
}

/// The last-known input of the single mandatory returned activation object.
/// The caller must only use it in the activation's unique resolution program.
pub(super) fn returned_activation_before(scope: &mut Scope) -> Option<Register> {
    let Some(PaidObject::ReturnedActivation(_)) = scope.payment_input else {
        return None;
    };
    // The runtime distinguishes the source from the paid object by a
    // source capture emitted when this activated frame is finalized.
    scope.source_object()?;
    Some(
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object)),
    )
}

/// Permanents that the payer sacrifices, other than exactly one: all of them,
/// or a number that the text or the payer fixes.
fn sacrificed_set(part: &ir::CostPart) -> bool {
    let ir::CostPart::Sacrifice {
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                ..
            },
        choose,
    } = part
    else {
        return false;
    };
    !matches!(choose, Some(ir::Count::Exactly(ir::Expr::Constant(1))))
}

/// An activation whose one cost part sacrifices a set, with or without its
/// source.
fn activation_set(activation: &NodeActivation, cost: &ir::Cost) -> Option<PaidObject> {
    use crate::AdditionalCostExtension as Extension;
    let sets = activation.additional_costs.iter().all(|cost| {
        matches!(
            cost,
            AdditionalCostSpec::PayLife(_)
                | AdditionalCostSpec::Extension(
                    Extension::SacrificeAnyNumber(_)
                        | Extension::SacrificePermanents { .. }
                        | Extension::Counted { .. }
                )
        )
    });
    if !sets || activation.additional_costs.is_empty() {
        return None;
    }
    let holder = |part: &ir::CostPart| {
        matches!(
            part,
            ir::CostPart::Sacrifice {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None
            }
        )
    };
    let source = cost
        .parts
        .iter()
        .position(holder)
        .and_then(|index| u32::try_from(index).ok());
    let mut chosen = cost.clone();
    chosen.parts.retain(|part| !holder(part));
    let component = sole_object_part(&chosen, sacrificed_set)?;
    // The component numbers count the printed parts, the source among them.
    let component = match source {
        Some(source) if source <= component => component + 1,
        Some(_) | None => component,
    };
    Some(PaidObject::Set {
        declaration: None,
        component,
        source,
    })
}

/// The component of the part that exiles one card of any kind from the hand.
fn hand_card(activation: &NodeActivation, cost: &ir::Cost) -> Option<u32> {
    let [
        AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ExileCardFromHand {
            color: None,
            mana_value_x: false,
        }),
    ] = activation.additional_costs.as_slice()
    else {
        return None;
    };
    let mut parts = cost
        .parts
        .iter()
        .enumerate()
        .filter(|(_, part)| matches!(part, ir::CostPart::Move { .. }));
    let (index, _) = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    u32::try_from(index).ok()
}

/// "The card exiled this way" in a comparison of characteristics, which the
/// card keeps as it moves (rules 400.7j and 608.2h). It is no recipient of an
/// action, so no other reader gets it.
pub(super) fn compared_hand_card(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    let CostObjectInput {
        payment: ir::PaymentRef::Activation,
        component,
        view: ir::CostObjectView::Performed,
        phase: ir::ObjectPhase::After,
    } = cost_object_input(object)?
    else {
        return None;
    };
    let Some(PaidObject::HandCard(index)) = scope.payment_input else {
        return None;
    };
    (component == [index]).then(|| {
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object))
    })
}

/// The component of the one part that chooses the object of a value-only
/// cost. Each of these payments locks its single object as the first ordered
/// choice of the ability.
fn value_only(activation: &NodeActivation, cost: &ir::Cost) -> Option<u32> {
    use crate::AdditionalCostExtension as Extension;
    let [payment] = activation.additional_costs.as_slice() else {
        return None;
    };
    let chooses: fn(&ir::CostPart) -> bool = if matches!(payment, AdditionalCostSpec::Exhaust(_)) {
        |part| {
            matches!(
                part,
                ir::CostPart::ChangeTapState {
                    tapped: true,
                    symbol: false,
                    ..
                }
            )
        }
    } else if matches!(
        payment,
        AdditionalCostSpec::Extension(Extension::DiscardPermanentsOfType { count: 1, .. })
    ) {
        |part| matches!(part, ir::CostPart::Discard { .. })
    } else if matches!(
        payment,
        AdditionalCostSpec::Exile(TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Graveyard,
            ..
        })
    ) {
        |part| matches!(part, ir::CostPart::Move { .. })
    } else {
        return None;
    };
    let mut parts = cost
        .parts
        .iter()
        .enumerate()
        .filter(|(_, part)| chooses(part));
    let (index, _) = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    u32::try_from(index).ok()
}

/// A singleton cost input retains its payment identity and component path.
/// The consumer must still establish that the payment supplies this object.
pub(super) struct CostObjectInput<'a> {
    pub payment: &'a ir::PaymentRef,
    pub component: &'a [u32],
    pub view: &'a ir::CostObjectView,
    pub phase: &'a ir::ObjectPhase,
}

pub(super) fn cost_object_input(object: &ir::ObjectRef) -> Option<CostObjectInput<'_>> {
    let ir::ObjectRef::Query { objects, index: 0 } = object else {
        return None;
    };
    let ir::ObjectSet::CostObjects {
        payment,
        component,
        view,
        phase,
    } = objects.as_ref()
    else {
        return None;
    };
    Some(CostObjectInput {
        payment,
        component,
        view,
        phase,
    })
}

/// Resolve a characteristic read only. The sacrificed permanent cannot
/// serve as a live effect recipient. Repeated reads share one parameter.
pub(super) fn object(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    let CostObjectInput {
        payment,
        component,
        view,
        phase,
    } = cost_object_input(object)?;
    let input = scope.payment_input?;
    let valid = match input {
        // Only the property read of the resolution names the witness.
        PaidObject::AttachedTap(_)
        | PaidObject::SacrificeSet { .. }
        | PaidObject::Set { .. }
        | PaidObject::HandCard(_)
        | PaidObject::RandomDiscard(_)
        | PaidObject::CastingWitness => return None,
        // Nothing moves, so each view and phase names the same card.
        PaidObject::CastingRevealed => true,
        // The card that the cost exiled is read as it is now, or as it was
        // before the payment (rule 608.2h).
        PaidObject::ExiledCard(_) => matches!(
            (view, phase),
            (ir::CostObjectView::Performed, ir::ObjectPhase::After)
                | (ir::CostObjectView::Inputs, ir::ObjectPhase::Before)
        ),
        PaidObject::CastingExiledCard => matches!(
            (view, phase),
            (ir::CostObjectView::Performed, ir::ObjectPhase::After)
        ),
        PaidObject::Discard(_)
        | PaidObject::ValueOnly(_)
        | PaidObject::Activation(_)
        | PaidObject::ReturnedActivation(_)
        | PaidObject::Casting
        | PaidObject::CastingSacrifice
        | PaidObject::CastingAt(_)
        | PaidObject::CastingSacrificeAt(_)
        | PaidObject::CastingExileCreature(_) => {
            matches!(
                (view, phase),
                (ir::CostObjectView::Inputs, ir::ObjectPhase::Before)
            )
        }
    };
    if !valid {
        return None;
    }
    let index = match (input, payment) {
        (
            PaidObject::Activation(index)
            | PaidObject::ReturnedActivation(index)
            | PaidObject::Discard(index)
            | PaidObject::ValueOnly(index)
            | PaidObject::ExiledCard(index),
            ir::PaymentRef::Activation,
        ) => index,
        (
            PaidObject::Casting
            | PaidObject::CastingSacrifice
            | PaidObject::CastingExiledCard
            | PaidObject::CastingRevealed,
            ir::PaymentRef::Casting { ability: 0 },
        ) => 0,
        (
            PaidObject::CastingAt(declaration) | PaidObject::CastingSacrificeAt(declaration),
            ir::PaymentRef::Casting { ability },
        ) if declaration == *ability => 0,
        (
            PaidObject::AttachedTap(_)
            | PaidObject::SacrificeSet { .. }
            | PaidObject::Set { .. }
            | PaidObject::HandCard(_)
            | PaidObject::RandomDiscard(_),
            _,
        )
        | (
            PaidObject::ExiledCard(_)
            | PaidObject::Activation(_)
            | PaidObject::ReturnedActivation(_)
            | PaidObject::Discard(_)
            | PaidObject::ValueOnly(_),
            ir::PaymentRef::Casting { .. },
        )
        | (
            PaidObject::Casting
            | PaidObject::CastingSacrifice
            | PaidObject::CastingAt(_)
            | PaidObject::CastingSacrificeAt(_)
            | PaidObject::CastingExileCreature(_)
            | PaidObject::CastingExiledCard
            | PaidObject::CastingRevealed
            | PaidObject::CastingWitness,
            ir::PaymentRef::Activation | ir::PaymentRef::Casting { .. },
        )
        | (_, ir::PaymentRef::Resolution(_) | ir::PaymentRef::Branch) => return None,
    };
    if component != [index] {
        return None;
    }
    if matches!(input, PaidObject::ReturnedActivation(_)) {
        return returned_activation_before(scope);
    }
    Some(
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object)),
    )
}

/// The objects that the set part of a cost took, as they were when it took
/// them (rules 601.2h and 608.2h).
pub(super) fn set(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let Some(PaidObject::Set {
        declaration,
        component: paid,
        ..
    }) = scope.payment_input
    else {
        return None;
    };
    let ir::ObjectSet::CostObjects {
        payment,
        component,
        view: ir::CostObjectView::Performed | ir::CostObjectView::Inputs,
        phase: ir::ObjectPhase::Before,
    } = objects
    else {
        return None;
    };
    let named = match (declaration, payment) {
        (Some(declaration), ir::PaymentRef::Casting { ability }) => declaration == *ability,
        (None, ir::PaymentRef::Activation) => true,
        (Some(_), ir::PaymentRef::Activation)
        | (None, ir::PaymentRef::Casting { .. })
        | (_, ir::PaymentRef::Resolution(_) | ir::PaymentRef::Branch) => false,
    };
    (named && component.as_slice() == [paid]).then(|| {
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::ObjectSet))
    })
}

/// The set of a cost that also sacrifices its source, when `objects` names
/// both parts. The source is one object more than the set holds.
pub(super) fn set_with_source(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let Some(PaidObject::Set {
        component,
        source: Some(source),
        ..
    }) = scope.payment_input
    else {
        return None;
    };
    let ir::ObjectSet::Union(parts) = objects else {
        return None;
    };
    let [first, second] = parts.as_slice() else {
        return None;
    };
    let holder = |objects: &ir::ObjectSet| {
        matches!(
            objects,
            ir::ObjectSet::CostObjects {
                payment: ir::PaymentRef::Activation,
                component,
                view: ir::CostObjectView::Performed,
                phase: ir::ObjectPhase::Before,
            } if component.as_slice() == [source]
        )
    };
    let other = if holder(first) {
        second
    } else if holder(second) {
        first
    } else {
        return None;
    };
    if source == component {
        return None;
    }
    set(scope, other)
}

/// "The revealed card": the card that the casting cost showed.
pub(super) fn revealed(scope: &mut Scope) -> Option<Register> {
    matches!(
        scope.payment_input,
        Some(PaidObject::CastingRevealed | PaidObject::CastingWitness)
    )
    .then(|| {
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object))
    })
}

/// "The sacrificed permanent": the one permanent sacrificed as this spell's
/// additional cost or this ability's activation cost (rules 601.2h, 602.2b
/// and 608.2h).
pub(super) fn sacrificed(scope: &mut Scope) -> Option<Register> {
    matches!(
        scope.payment_input,
        Some(
            PaidObject::CastingSacrifice
                | PaidObject::CastingSacrificeAt(_)
                | PaidObject::Activation(_)
        )
    )
    .then(|| {
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object))
    })
}

/// Only the performed move supplies the discarded card. Its new incarnation
/// can be read for information, never used as a chosen hand object.
pub(super) fn random_discard(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    filter: &ir::ObjectFilter,
) -> Option<Register> {
    let PaidObject::RandomDiscard(index) = scope.payment_input? else {
        return None;
    };
    let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Activation,
        component,
        view: ir::CostObjectView::Performed,
        phase: ir::ObjectPhase::After,
    } = objects
    else {
        return None;
    };
    if component.as_slice() != [index]
        || !matches!(
            filter,
            ir::ObjectFilter::Property {
                property: ir::Property::ColorCount,
                test: ir::NumberTest::Compare {
                    value: ir::Expr::Constant(_),
                    ..
                }
            }
        )
    {
        return None;
    }
    Some(
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::ObjectSet)),
    )
}

/// The one card that the cost discarded at random, as the set of public
/// results of the payment. Its mana value is the same in each zone, and a
/// card that left for a hidden zone has none (rules 202.3 and 701.9c), so
/// no other characteristic is read here.
pub(super) fn random_discard_card(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    let PaidObject::RandomDiscard(index) = scope.payment_input? else {
        return None;
    };
    let input = cost_object_input(object)?;
    if !matches!(input.payment, ir::PaymentRef::Activation) || input.component != [index] {
        return None;
    }
    Some(
        *scope
            .paid_object
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::ObjectSet)),
    )
}

/// Count a single performed payment by its actual characteristics. A
/// sacrifice tests the departed permanent. A discard tests the card.
/// Never substitute the targets or the source for this cost component.
pub(super) fn matching(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    filter: &ir::ObjectFilter,
) -> Option<Register> {
    use vizier_rules::{Capability, Operation, SelectorKind};
    let ir::ObjectSet::CostObjects {
        payment,
        component,
        view: ir::CostObjectView::Performed,
        phase,
    } = objects
    else {
        return None;
    };
    let (selector, operand) = match (scope.payment_input?, payment, phase, filter) {
        (
            PaidObject::Activation(index),
            ir::PaymentRef::Activation,
            ir::ObjectPhase::Before,
            ir::ObjectFilter::Subtype(kind),
        ) if component.as_slice() == [index] => {
            let value = super::vocabulary::permanent_subtype_name(kind)?.to_owned();
            let out = scope.emitter.register(ValueType::Subtype);
            scope.emitter.push(Operation::ConstSubtype { out, value });
            (SelectorKind::ObjectsInSetWithSubtype, out)
        }
        (
            PaidObject::Discard(index),
            ir::PaymentRef::Activation,
            ir::ObjectPhase::After,
            ir::ObjectFilter::CardType(kind),
        ) if component.as_slice() == [index] => {
            let value = super::vocabulary::permanent_type(kind)?;
            (
                SelectorKind::ObjectsInSetByCardType,
                scope.emitter.constant(i64::from(value.runtime_bit())),
            )
        }
        (
            PaidObject::CastingExileCreature(declaration),
            ir::PaymentRef::Casting { ability },
            ir::ObjectPhase::Before,
            ir::ObjectFilter::AllOf(filters),
        ) if declaration == *ability && component.as_slice() == [0] => {
            let ([
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::Subtype(kind),
            ]
            | [
                ir::ObjectFilter::Subtype(kind),
                ir::ObjectFilter::CardType(CardType::Creature),
            ]) = filters.as_slice()
            else {
                return None;
            };
            // The cost guarantees a creature. Test its subtype on the
            // last-known battlefield object, before the exile.
            let value = super::vocabulary::permanent_subtype_name(kind)?.to_owned();
            let out = scope.emitter.register(ValueType::Subtype);
            scope.emitter.push(Operation::ConstSubtype { out, value });
            (SelectorKind::ObjectsInSetWithSubtype, out)
        }
        _ => return None,
    };
    let input = *scope
        .paid_object
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope
        .emitter
        .push(Operation::AsObjectSet { out: set, input });
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs: vec![set, operand],
        maximum: 1,
    });
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ir::{CostObjectView as View, ObjectPhase as Phase, PaymentRef as Payment};

    #[test]
    fn singleton_cost_input_preserves_resolution_receipt_and_component() {
        let query = |index| ir::ObjectRef::Query {
            objects: Box::new(ir::ObjectSet::CostObjects {
                payment: Payment::Resolution(ir::ResultId(7)),
                component: vec![0],
                view: View::Inputs,
                phase: Phase::Before,
            }),
            index,
        };
        let reference = query(0);
        let input = cost_object_input(&reference).unwrap();
        assert!(matches!(input.payment, Payment::Resolution(id) if id.0 == 7));
        assert_eq!(input.component, &[0]);
        assert!(matches!(input.view, View::Inputs));
        assert!(matches!(input.phase, Phase::Before));
        assert!(cost_object_input(&query(1)).is_none());
        assert!(cost_object_input(&ir::ObjectRef::Source).is_none());
    }

    #[test]
    fn discarded_card_filter_requires_the_performed_component_after_discard() {
        let mut scope = Scope::default();
        let filter = ir::ObjectFilter::CardType(CardType::Land);
        let query = |payment, component, view, phase| ir::ObjectSet::CostObjects {
            payment,
            component,
            view,
            phase,
        };
        let actual = query(Payment::Activation, vec![1], View::Performed, Phase::After);
        assert!(matching(&mut scope, &actual, &filter).is_none());
        scope.payment_input = Some(PaidObject::Discard(1));
        for invalid in [
            query(Payment::Activation, vec![0], View::Performed, Phase::After),
            query(Payment::Activation, vec![1], View::Performed, Phase::Before),
            query(Payment::Activation, vec![1], View::Inputs, Phase::After),
            query(
                Payment::Casting { ability: 0 },
                vec![1],
                View::Performed,
                Phase::After,
            ),
        ] {
            assert!(matching(&mut scope, &invalid, &filter).is_none());
            assert!(scope.paid_object.is_none());
        }
        assert!(matching(&mut scope, &actual, &filter).is_some());
    }

    #[test]
    fn random_discard_reads_only_its_performed_activation_result() {
        let mut scope = Scope {
            payment_input: Some(PaidObject::RandomDiscard(1)),
            ..Scope::default()
        };
        let filter = ir::ObjectFilter::Property {
            property: ir::Property::ColorCount,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(1),
            },
        };
        let query = |payment, component, view, phase| ir::ObjectSet::CostObjects {
            payment,
            component,
            view,
            phase,
        };
        for invalid in [
            query(Payment::Activation, vec![0], View::Performed, Phase::After),
            query(
                Payment::Activation,
                vec![1, 0],
                View::Performed,
                Phase::After,
            ),
            query(Payment::Activation, vec![1], View::Inputs, Phase::After),
            query(Payment::Activation, vec![1], View::Performed, Phase::Before),
            query(Payment::Branch, vec![1], View::Performed, Phase::After),
        ] {
            assert!(random_discard(&mut scope, &invalid, &filter).is_none());
            assert!(scope.paid_object.is_none());
        }
        let paid = query(Payment::Activation, vec![1], View::Performed, Phase::After);
        let read = random_discard(&mut scope, &paid, &filter).unwrap();
        assert_eq!(read.value_type, ValueType::ObjectSet);
        assert_eq!(random_discard(&mut scope, &paid, &filter), Some(read));
    }

    #[test]
    fn exiled_creature_subtype_reads_only_the_named_performed_cost() {
        let filter: ir::ObjectFilter = serde_json::from_value(serde_json::json!({
            "kind":"AllOf", "args":[
                {"kind":"CardType", "args":"Creature"},
                {"kind":"Subtype", "args":"Thrull"}
            ]
        }))
        .unwrap();
        let query = |payment, component, view, phase| ir::ObjectSet::CostObjects {
            payment,
            component,
            view,
            phase,
        };
        let mut scope = Scope {
            payment_input: Some(PaidObject::CastingExileCreature(3)),
            ..Scope::default()
        };
        for invalid in [
            query(
                Payment::Casting { ability: 2 },
                vec![0],
                View::Performed,
                Phase::Before,
            ),
            query(
                Payment::Casting { ability: 3 },
                vec![1],
                View::Performed,
                Phase::Before,
            ),
            query(
                Payment::Casting { ability: 3 },
                vec![0],
                View::Inputs,
                Phase::Before,
            ),
            query(
                Payment::Casting { ability: 3 },
                vec![0],
                View::Performed,
                Phase::After,
            ),
            query(Payment::Activation, vec![0], View::Performed, Phase::Before),
        ] {
            assert!(matching(&mut scope, &invalid, &filter).is_none());
        }
        assert!(scope.paid_object.is_none());
        let actual = query(
            Payment::Casting { ability: 3 },
            vec![0],
            View::Performed,
            Phase::Before,
        );
        assert!(matching(&mut scope, &actual, &filter).is_some());
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsInSetWithSubtype,
                maximum: 1,
                ..
            }
        )));
    }

    #[test]
    fn payment_reads_require_the_exact_single_input_and_share_one_parameter() {
        let query = |payment, component, view, phase, index| ir::ObjectRef::Query {
            objects: Box::new(ir::ObjectSet::CostObjects {
                payment,
                component,
                view,
                phase,
            }),
            index,
        };
        let input = |payment, component| query(payment, component, View::Inputs, Phase::Before, 0);
        let activation = input(Payment::Activation, vec![2]);
        let spell = input(Payment::Casting { ability: 0 }, vec![0]);
        let mut scope = Scope::default();
        assert!(object(&mut scope, &activation).is_none());
        scope.payment_input = Some(PaidObject::Activation(2));
        for invalid in [
            spell.clone(),
            input(Payment::Casting { ability: 0 }, vec![2]),
            input(Payment::Resolution(ir::ResultId(2)), vec![2]),
            input(Payment::Branch, vec![2]),
            input(Payment::Activation, vec![1]),
            input(Payment::Activation, vec![2, 0]),
            query(
                Payment::Activation,
                vec![2],
                View::Performed,
                Phase::Before,
                0,
            ),
            query(Payment::Activation, vec![2], View::Inputs, Phase::After, 0),
            query(Payment::Activation, vec![2], View::Inputs, Phase::Before, 1),
        ] {
            assert!(object(&mut scope, &invalid).is_none());
        }
        assert!(scope.paid_object.is_none());
        let paid = object(&mut scope, &activation).unwrap();
        assert_eq!(object(&mut scope, &activation), Some(paid));
        assert_eq!(
            scope
                .emitter
                .finish(vizier_rules::ProgramKind::Resolution)
                .parameters,
            [paid]
        );

        let mut scope = Scope {
            payment_input: Some(PaidObject::Casting),
            ..Scope::default()
        };
        assert!(object(&mut scope, &input(Payment::Casting { ability: 1 }, vec![0])).is_none());
        assert!(object(&mut scope, &input(Payment::Activation, vec![0])).is_none());
        assert!(object(&mut scope, &spell).is_some());
        let mut scope = Scope {
            payment_input: Some(PaidObject::ExiledCard(0)),
            ..Scope::default()
        };
        assert!(object(&mut scope, &input(Payment::Activation, vec![0])).is_some());
        for invalid in [
            input(Payment::Activation, vec![1]),
            query(
                Payment::Activation,
                vec![0],
                View::Performed,
                Phase::Before,
                0,
            ),
            query(
                Payment::Activation,
                vec![1],
                View::Performed,
                Phase::After,
                0,
            ),
            query(
                Payment::Activation,
                vec![0],
                View::Performed,
                Phase::After,
                1,
            ),
            query(
                Payment::Casting { ability: 0 },
                vec![0],
                View::Performed,
                Phase::After,
                0,
            ),
        ] {
            assert!(object(&mut scope, &invalid).is_none());
        }
        let moved = query(
            Payment::Activation,
            vec![0],
            View::Performed,
            Phase::After,
            0,
        );
        assert!(object(&mut scope, &moved).is_some());
    }
}

/// The performed objects of both cost components, preserving their phase.
pub(super) fn sacrifice_union(
    scope: &Scope,
    objects: &ir::ObjectSet,
    phase: &ir::ObjectPhase,
) -> bool {
    let Some(PaidObject::SacrificeSet { source, chosen }) = scope.payment_input else {
        return false;
    };
    let ir::ObjectSet::Union(parts) = objects else {
        return false;
    };
    if parts.len() != 2 {
        return false;
    }
    let has = |index| {
        parts.iter().any(|part| matches!(part, ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Activation, component, view: ir::CostObjectView::Performed, phase: actual,
    } if component.as_slice() == [index] && matches!((actual, phase),
        (ir::ObjectPhase::Before, ir::ObjectPhase::Before) | (ir::ObjectPhase::After, ir::ObjectPhase::After))))
    };
    has(source) && has(chosen)
}

#[cfg(test)]
mod sacrifice_set_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, Operation, ValueType};

    #[test]
    fn sword_of_the_ages_uses_paid_set_and_separate_source() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"201f2434-96b3-408c-a5ce-74d0675920ed", "name":"Sword of the Ages",
            "layout":"normal", "mana_cost":"{6}", "type_line":"Artifact", "keywords":[],
            "oracle_text":"This artifact enters tapped.\n{T}, Sacrifice this artifact and any number of creatures you control: This artifact deals X damage to any target, where X is the total power of the creatures sacrificed this way, then exile this artifact and those creature cards."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = card.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.program.operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::DealSacrificedPowerDamageAndExile,
                            ..
                        }
                    )
                })
            })
            .unwrap();
        assert_eq!(
            ability.spec.activation.as_ref().unwrap().source_disposition,
            ActivationSourceDisposition::Sacrifice
        );
        assert!(
            matches!(ability.spec.additional_costs.as_slice(), [AdditionalCostSpec::Extension(crate::AdditionalCostExtension::SacrificeAnyNumber(TargetSpecPredicate::SourceControllerPermanentTypes(types)))] if types == &[PermanentType::Creature])
        );
        assert_eq!(
            ability
                .program
                .parameters
                .iter()
                .map(|r| r.value_type)
                .collect::<Vec<_>>(),
            [ValueType::Target, ValueType::ObjectSet, ValueType::Object]
        );
        assert!(ability.program.operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::DealSacrificedPowerDamageAndExile, inputs, .. } if inputs == &ability.program.parameters)));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn sacrifice_receipt_requires_both_exact_components_and_phase() {
        let scope = Scope {
            payment_input: Some(PaidObject::SacrificeSet {
                source: 1,
                chosen: 2,
            }),
            ..Scope::default()
        };
        let set = |indices: [u32; 2], phase| {
            ir::ObjectSet::Union(
                indices
                    .into_iter()
                    .map(|index| ir::ObjectSet::CostObjects {
                        payment: ir::PaymentRef::Activation,
                        component: vec![index],
                        view: ir::CostObjectView::Performed,
                        phase: if phase {
                            ir::ObjectPhase::Before
                        } else {
                            ir::ObjectPhase::After
                        },
                    })
                    .collect(),
            )
        };
        assert!(sacrifice_union(
            &scope,
            &set([1, 2], true),
            &ir::ObjectPhase::Before
        ));
        assert!(sacrifice_union(
            &scope,
            &set([2, 1], false),
            &ir::ObjectPhase::After
        ));
        assert!(!sacrifice_union(
            &scope,
            &set([1, 1], true),
            &ir::ObjectPhase::Before
        ));
        assert!(!sacrifice_union(
            &scope,
            &set([1, 2], true),
            &ir::ObjectPhase::After
        ));
        assert!(!sacrifice_union(
            &scope,
            &set([1, 3], true),
            &ir::ObjectPhase::Before
        ));
    }
}

#[cfg(test)]
mod returned_activation_tests {
    use super::*;

    fn sample_cost() -> ir::Cost {
        serde_json::from_value(serde_json::json!({"parts":["TapSymbol", {"Move":{
            "destination":{"OwnersHand":{"counters":[],"states":[]}},
            "selections":[{"choose":{"Exactly":{"kind":"Constant","args":1}},
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},
                    "kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Land"},{"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}]}}}}]
        }}]})).unwrap()
    }

    #[test]
    fn return_input_requires_one_chosen_battlefield_permanent() {
        let mut cost = sample_cost();
        assert_eq!(sole_object_part(&cost, returned_permanent_part), Some(1));
        let ir::CostPart::Move { selections, .. } = &mut cost.parts[1] else {
            panic!()
        };
        selections[0].choose = Some(ir::Count::Exactly(ir::Expr::Constant(2)));
        assert_eq!(sole_object_part(&cost, returned_permanent_part), None);
        let mut cost = sample_cost();
        let repeated = cost.parts[1].clone();
        cost.parts.push(repeated);
        assert_eq!(sole_object_part(&cost, returned_permanent_part), None);
        let mut cost = sample_cost();
        let ir::CostPart::Move { selections, .. } = &mut cost.parts[1] else {
            panic!()
        };
        selections[0].objects = ir::ObjectSet::One(ir::ObjectRef::Source);
        selections[0].choose = None;
        assert_eq!(sole_object_part(&cost, returned_permanent_part), None);
        let mut cost = sample_cost();
        let ir::CostPart::Move { selections, .. } = &mut cost.parts[1] else {
            panic!()
        };
        selections[0].choose = None;
        assert_eq!(sole_object_part(&cost, returned_permanent_part), None);
    }

    #[test]
    fn lowered_activation_identifies_the_printed_return_component() {
        let cost = sample_cost();
        let limits = ir::ActivationLimits {
            once: false,
            once_each_turn: false,
            sorcery: false,
            condition: None,
            activators: None,
            keyword: None,
            modifiers: vec![],
        };
        let activation = super::super::activation::lower_activation(
            &mut super::super::context::Lowering::default(),
            &ir::ActivationOrigin::Ordinary,
            &cost,
            &limits,
        )
        .unwrap();
        assert_eq!(
            PaidObject::activated(&activation, &cost),
            Some(PaidObject::ReturnedActivation(1))
        );
        let mut ambiguous = cost.clone();
        ambiguous.parts.push(cost.parts[1].clone());
        assert_eq!(PaidObject::activated(&activation, &ambiguous), None);
    }

    #[test]
    fn returned_activation_read_is_specific_and_reuses_the_parameter() {
        let mut scope = Scope::default();
        assert_eq!(returned_activation_before(&mut scope), None);
        scope.payment_input = Some(PaidObject::Activation(1));
        assert_eq!(returned_activation_before(&mut scope), None);
        scope.payment_input = Some(PaidObject::ReturnedActivation(1));
        assert_eq!(returned_activation_before(&mut scope), None);
        scope.bindings = super::super::bindings::Bindings::with_source();
        let source = scope.source_object().unwrap();
        let paid = returned_activation_before(&mut scope).unwrap();
        assert_eq!(returned_activation_before(&mut scope), Some(paid));
        assert_eq!(
            scope
                .emitter
                .finish(vizier_rules::ProgramKind::Resolution)
                .parameters,
            [source, paid]
        );
    }
}

#[cfg(test)]
mod random_discard_value_tests {
    use crate::oracle_node::CompilePath;

    fn compiles(read: &str) -> bool {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"71a176ce-cbe7-4cec-a2ca-58abf59ad964", "name":"Pyromancy",
            "layout":"normal", "mana_cost":"{2}{R}{R}", "type_line":"Enchantment", "keywords":[],
            "oracle_text":format!("{{3}}, Discard a card at random: This enchantment deals damage to any target equal to the {read} of the discarded card.")
        }))
        .unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        path == CompilePath::Node && card.is_ok()
    }

    /// Only the mana value is the same in each zone that the card can go to.
    #[test]
    fn a_card_discarded_at_random_gives_its_mana_value_only() {
        assert!(compiles("mana value"));
        assert!(!compiles("power"));
    }
}

#[cfg(test)]
mod exiled_permanent_read_tests {
    use crate::oracle_node::CompilePath;

    fn compiles(cost: &str) -> bool {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"48cf6b88-6bca-49d4-9951-36d98befa588", "name":"Generic Copier",
            "layout":"normal", "mana_cost":"{1}{U}", "type_line":"Artifact Creature — Robot",
            "keywords":[], "power":"1", "toughness":"3",
            "oracle_text":format!("{{1}}{{U}}, {cost}: This creature becomes a copy of the exiled creature, except it has \"Whenever this creature deals combat damage to a player, draw cards equal to its base power.\"")
        }))
        .unwrap();
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        path == CompilePath::Node && card.is_ok()
    }

    /// A token leaves no card in exile, so only a nontoken permanent is read
    /// there.
    #[test]
    fn an_exiled_permanent_is_read_only_if_it_is_a_card() {
        assert!(compiles(
            "Exile another nontoken artifact creature you control"
        ));
        assert!(!compiles("Exile another artifact creature you control"));
    }
}
