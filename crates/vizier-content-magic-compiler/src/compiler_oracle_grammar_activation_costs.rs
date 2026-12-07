//! Typed activation costs, timing, and restrictions from Oracle Grammar.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::ordinary_activation;
use crate::compiler_activated::cycling::hand_discard;
use crate::{
    ActivationAuthority, ActivationCondition, ActivationConditionValue,
    ActivationSourceDisposition, ActivationSpec, ActivationTiming, ActivationTracking,
    AdditionalCostExtension, AdditionalCostSpec, ManaCostExpr, NumberExpr, PermanentType,
    TargetSpecPredicate,
};

use super::{activation::controlled_creatures, spell_program, target_move};

pub(super) fn graveyard_source_exile(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    let [
        mana @ ir::CostPart::Mana(_),
        ir::CostPart::Move {
            selections,
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !arrival.states.is_empty()
        || !arrival.counters.is_empty()
        || !matches!(
            selections.as_slice(),
            [ir::CostObjectSelection {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            }]
        )
    {
        return None;
    }
    let mut activation = fixed_activation_parts(std::slice::from_ref(mana), limits)?;
    activation.active_zones = Some(vec![crate::AbilityZone::Graveyard]);
    activation.source_disposition = ActivationSourceDisposition::Exile;
    Some(activation)
}

pub(super) fn mana_and_tap(parts: &[ir::CostPart]) -> Option<ActivationSpec> {
    let (symbols, taps_source) = match parts {
        [ir::CostPart::TapSymbol] => (&[][..], true),
        [ir::CostPart::Mana(symbols)] => (symbols.as_slice(), false),
        [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol] => (symbols.as_slice(), true),
        _ => return None,
    };
    let symbols = match symbols {
        [ir::ManaSymbol::Generic(0)] => Vec::new(),
        symbols
            if symbols.iter().all(|symbol| {
                !matches!(symbol, ir::ManaSymbol::X | ir::ManaSymbol::Generic(0))
            }) =>
        {
            super::super::casting::parsed_mana_symbols(symbols)?.symbols
        }
        _ => return None,
    };
    Some(ordinary_activation(ManaCostExpr { symbols }, taps_source))
}

/// The untap symbol is a mandatory untap of the ability's own permanent.
fn is_source_untap_symbol(part: &ir::CostPart) -> bool {
    matches!(part,
        ir::CostPart::ChangeTapState { selections, symbol: true, tapped: false }
        if matches!(selections.as_slice(), [ir::CostObjectSelection {
            choose: None,
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
        }])
    )
}

fn mana_and_untap_symbol(
    parts: &[ir::CostPart],
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    let (symbol, mana) = parts.split_last()?;
    if !is_source_untap_symbol(symbol) || !unrestricted_activation(limits) {
        return None;
    }
    let mut activation = match mana {
        [] => ordinary_activation(
            ManaCostExpr {
                symbols: Vec::new(),
            },
            false,
        ),
        [ir::CostPart::Mana(_)] => mana_and_tap(mana)?,
        _ => return None,
    };
    activation.untaps_source = true;
    Some(activation)
}

pub(super) fn hand_source_discard(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    let [
        mana @ ..,
        ir::CostPart::Discard {
            count: ir::Expr::Constant(1),
            filter: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            random: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !unrestricted_activation(limits) {
        return None;
    }
    let activation = match mana {
        [] => ordinary_activation(
            ManaCostExpr {
                symbols: Vec::new(),
            },
            false,
        ),
        [ir::CostPart::Mana(_)] => mana_and_tap(mana)?,
        _ => return None,
    };
    Some(hand_discard(activation))
}

pub(super) fn unrestricted_activation(limits: &ir::ActivationLimits) -> bool {
    base_activation_limits(limits, false) && limits.modifiers.is_empty()
}

pub(super) fn base_activation_limits(
    limits: &ir::ActivationLimits,
    at_sorcery_speed: bool,
) -> bool {
    let ir::ActivationLimits {
        once,
        once_each_turn,
        sorcery,
        condition,
        activators,
        keyword,
        modifiers: _,
    } = limits;
    !once
        && !once_each_turn
        && *sorcery == at_sorcery_speed
        && condition.is_none()
        && activators.is_none()
        && keyword.is_none()
}

pub(super) fn fixed_activation(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    fixed_activation_parts(&cost.parts, limits)
}

pub(super) fn fixed_activation_parts(
    parts: &[ir::CostPart],
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    let boast = matches!(limits.keyword, Some(ir::ActivatedKeyword::Boast))
        && limits.once_each_turn
        && !limits.sorcery
        && limits.activators.is_none()
        && limits.condition.is_none();
    let (tracking_limit, opponents_only) = match limits.modifiers.as_slice() {
        [] => (None, false),
        [
            ir::Change::ActivationRule(ir::ActivationRule::OnlyBy(ir::PlayerSet::OpponentsOf(
                ir::PlayerRef::AbilityController,
            ))),
        ] if limits.activators.is_none() => (None, true),
        _ => (Some(tracking_limit(limits)?), false),
    };
    let lifetime = match limits.keyword {
        None => limits.once.then_some(ActivationTracking::OncePerObject),
        Some(ir::ActivatedKeyword::Exhaust) if limits.once => Some(ActivationTracking::Exhaust),
        Some(ir::ActivatedKeyword::PowerUp) if limits.once => Some(ActivationTracking::PowerUp),
        Some(ir::ActivatedKeyword::Boast) if boast && !limits.once => None,
        Some(_) => return None,
    };
    if lifetime.is_some()
        && (limits.once_each_turn
            || tracking_limit.is_some()
            || matches!(parts, [ir::CostPart::Loyalty(_)]))
    {
        return None;
    }
    let mut activation = match parts {
        [ir::CostPart::Waterbend(symbols)] => {
            if symbols.is_empty()
                || !symbols.iter().all(|symbol| {
                    matches!(
                        symbol,
                        ir::ManaSymbol::Generic(_) | ir::ManaSymbol::Color(_)
                    )
                })
            {
                return None;
            }
            let mana = super::super::casting::parsed_mana_symbols(symbols)?;
            let mut activation = ordinary_activation(mana, false);
            activation.dynamic_mana_cost = Some(crate::ActivationManaCost::Waterbend);
            activation
        }
        [ir::CostPart::Loyalty(expression)] if limits.sorcery && limits.activators.is_none() => {
            use ir::Expr;
            use vizier_content_magic::LoyaltyCost;
            let loyalty_cost = match expression {
                Expr::Constant(delta) => LoyaltyCost::Fixed(*delta),
                Expr::Multiply(left, right)
                    if matches!(
                        (left.as_ref(), right.as_ref()),
                        (Expr::Constant(-1), Expr::AnnouncedX)
                            | (Expr::AnnouncedX, Expr::Constant(-1))
                    ) =>
                {
                    LoyaltyCost::RemoveChosenX
                }
                _ => return None,
            };
            let mut activation = ordinary_activation(
                ManaCostExpr {
                    symbols: Vec::new(),
                },
                false,
            );
            activation.mana_cost = None;
            activation.loyalty_cost = Some(loyalty_cost);
            activation.tracking = ActivationTracking::OnceEachTurn;
            activation
        }
        [prior @ .., ir::CostPart::RemoveCounters { removals }] => {
            let cost = super::counters::paid_source_counters(removals)?;
            let mut activation = if prior.is_empty() {
                ordinary_activation(
                    ManaCostExpr {
                        symbols: Vec::new(),
                    },
                    false,
                )
            } else {
                mana_and_tap(prior)?
            };
            activation.source_counter_cost = Some(cost);
            if activation
                .mana_cost
                .as_ref()
                .is_some_and(|cost| cost.symbols.is_empty())
            {
                activation.mana_cost = None;
            }
            activation
        }
        [
            prior @ ..,
            ir::CostPart::Move {
                destination:
                    ir::MovementDestination::Exile {
                        visibility: ir::ExileVisibility::FaceUp,
                        arrival,
                    },
                selections,
            },
        ] if arrival.counters.is_empty()
            && arrival.states.is_empty()
            && matches!(
                selections.as_slice(),
                [ir::CostObjectSelection {
                    choose: None,
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                }]
            ) =>
        {
            let mut activation = if prior.is_empty() {
                ordinary_activation(
                    ManaCostExpr {
                        symbols: Vec::new(),
                    },
                    false,
                )
            } else {
                mana_and_tap(prior)?
            };
            activation.source_disposition = ActivationSourceDisposition::Exile;
            activation
        }
        [
            prior @ ..,
            ir::CostPart::Sacrifice {
                objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            },
        ] => {
            let mut activation = if prior.is_empty() {
                ordinary_activation(
                    ManaCostExpr {
                        symbols: Vec::new(),
                    },
                    false,
                )
            } else {
                mana_and_tap(prior)?
            };
            activation.source_disposition = ActivationSourceDisposition::Sacrifice;
            activation
        }
        _ => mana_and_tap(parts).or_else(|| mana_and_untap_symbol(parts, limits))?,
    };
    match limits.activators {
        None if opponents_only => {
            activation.authority = ActivationAuthority::OpponentsOfSourceController;
        }
        None => {}
        Some(ir::PlayerSet::All) => activation.authority = ActivationAuthority::AnyPlayer,
        Some(_) => return None,
    }
    activation.timing = match (limits.sorcery, limits.condition.as_ref()) {
        (true, None) => ActivationTiming::Sorcery,
        (false, None) => ActivationTiming::Any,
        (false, Some(ir::Condition::Window(ir::TurnWindow::Combat))) => ActivationTiming::Combat,
        (false, Some(ir::Condition::Window(ir::TurnWindow::DeclareBlockers))) => {
            ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false)
        }
        (false, Some(ir::Condition::Window(ir::TurnWindow::EndOfCombatStep))) => {
            ActivationTiming::during_step(crate::TriggerStep::EndOfCombat, false)
        }
        (false, Some(ir::Condition::Window(ir::TurnWindow::Upkeep))) => {
            ActivationTiming::during_step(crate::TriggerStep::Upkeep, false)
        }
        (false, Some(ir::Condition::AllOf(parts))) => {
            let (timing, condition) = guarded_window(parts)?;
            activation.conditions.push(condition);
            timing
        }
        (
            false,
            Some(ir::Condition::PlayerState {
                player: ir::PlayerRef::AbilityController,
                state: ir::PlayerState::InTheirUpkeep,
            }),
        ) => ActivationTiming::during_step(crate::TriggerStep::Upkeep, true),
        (false, Some(ir::Condition::PlayerIsActive(ir::PlayerRef::AbilityController))) => {
            ActivationTiming::ControllerTurn
        }
        (false, Some(condition))
            if activation.authority == ActivationAuthority::Controller
                && matches!(
                    super::conditions::lower(condition),
                    Some(crate::EffectCondition::SourceControllerHandEmpty)
                ) =>
        {
            activation
                .conditions
                .push(crate::compiler_hellbent::activation_condition());
            ActivationTiming::Any
        }
        (sorcery, Some(condition)) => {
            if let Some(subtype) = graveyard_subtype(condition) {
                if activation.authority != ActivationAuthority::Controller {
                    return None;
                }
                activation.graveyard_subtype = Some(subtype.to_owned());
            } else {
                activation.conditions.push(
                    fixed_condition(condition).or_else(|| creature_power_condition(condition))?,
                );
            }
            if sorcery {
                ActivationTiming::Sorcery
            } else {
                ActivationTiming::Any
            }
        }
    };
    if boast {
        crate::compiler_activated::boast::apply_limit(&mut activation)?;
    } else if limits.once_each_turn {
        activation.tracking = ActivationTracking::OnceEachTurn;
    } else if let Some(limit) = lifetime.or(tracking_limit) {
        activation.tracking = limit;
    }
    Some(activation)
}

pub(super) fn graveyard_subtype(condition: &ir::Condition) -> Option<&'static str> {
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
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Subtype(subtype),
    } = objects.as_ref()
    else {
        return None;
    };
    super::tokens::creature_subtype(subtype)
}

fn tracking_limit(limits: &ir::ActivationLimits) -> Option<ActivationTracking> {
    if limits.once_each_turn {
        return None;
    }
    if let [ir::Change::ActivationRule(ir::ActivationRule::MaxPerTurn(ir::Expr::Constant(count)))] =
        limits.modifiers.as_slice()
    {
        return (*count > 0)
            .then(|| {
                u32::try_from(*count)
                    .ok()
                    .map(ActivationTracking::AtMostEachTurn)
            })
            .flatten();
    }
    snow_land_limit(limits).map(ActivationTracking::AtMostEachTurnByControlledSnowBasicLand)
}

pub(super) fn fixed_condition(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ir::{
        Comparison, Condition, EventZone, Expr, ObjectFilter as Filter, ObjectKind, ObjectSet,
        PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };
    use oracle_ir_grammar::model::mtg_types::{SubType, SuperType};
    use vizier_rules::IntegerComparison;

    match condition {
        Condition::PlayerState {
            player: AbilityController,
            state: ir::PlayerState::CitysBlessing,
        } => Some(ActivationCondition {
            value: ActivationConditionValue::ActivatorHasCitysBlessing,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        }),
        Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter:
                Filter::Counters {
                    kind: Some(kind),
                    comparison: Comparison::Equal,
                    value: Expr::Constant(0),
                },
        } => Some(ActivationCondition {
            value: ActivationConditionValue::SourceCounterCount(super::permanents::counter(kind)?),
            comparison: IntegerComparison::Equal,
            operand: 0,
        }),
        condition
            if let Some((AbilityController, Filter::AllOf(filters), 1)) =
                control_count(condition)
                && matches!(
                    filters.as_slice(),
                    [
                        Filter::Subtype(SubType::Mountain),
                        Filter::Supertype(SuperType::Snow),
                    ] | [
                        Filter::Supertype(SuperType::Snow),
                        Filter::Subtype(SubType::Mountain),
                    ]
                ) =>
        {
            Some(ActivationCondition {
                value: ActivationConditionValue::ActivatorControlsSnowMountain,
                comparison: IntegerComparison::GreaterThanOrEqual,
                operand: 1,
            })
        }
        condition
            if let Some((AbilityController, Filter::AllOf(filters), 1)) =
                control_count(condition)
                && matches!(
                    filters.as_slice(),
                    [
                        Filter::CardType(CardType::Creature),
                        Filter::HasKeyword(ir::Keyword::Flying)
                    ] | [
                        Filter::HasKeyword(ir::Keyword::Flying),
                        Filter::CardType(CardType::Creature)
                    ]
                ) =>
        {
            Some(ActivationCondition {
                value: ActivationConditionValue::ActivatorControlsCreatureWithFlying,
                comparison: IntegerComparison::GreaterThanOrEqual,
                operand: 1,
            })
        }
        Condition::Compare {
            left:
                Expr::CountDistinct {
                    objects,
                    property: ir::DistinctProperty::Powers,
                },
            test:
                ir::NumberTest::Compare {
                    comparison: Comparison::GreaterOrEqual,
                    value: Expr::Constant(count),
                },
        } if *count >= 0
            && matches!(
                objects.as_ref(),
                ObjectSet::Zone {
                    scope: ZoneScope::Shared(EventZone::Battlefield),
                    kind: ObjectKind::Permanent,
                    filter,
                } if controlled_creatures(filter)
            ) =>
        {
            Some(ActivationCondition {
                value: ActivationConditionValue::ActivatorDistinctCreaturePowerCount,
                comparison: IntegerComparison::GreaterThanOrEqual,
                operand: *count,
            })
        }
        Condition::Compare {
            left: Expr::CountObjects(objects),
            test:
                ir::NumberTest::Compare {
                    comparison: Comparison::Equal,
                    value: Expr::Constant(count),
                },
        } if *count >= 0
            && matches!(
                objects.as_ref(),
                ObjectSet::Zone {
                    scope: ZoneScope::Players {
                        zone: EventZone::Hand,
                        players: One(AbilityController)
                    },
                    kind: ObjectKind::Card,
                    filter: Filter::Any,
                }
            ) =>
        {
            Some(ActivationCondition {
                value: ActivationConditionValue::ActivatorHandSize,
                comparison: IntegerComparison::Equal,
                operand: *count,
            })
        }
        _ => None,
    }
}

fn guarded_window(parts: &[ir::Condition]) -> Option<(ActivationTiming, ActivationCondition)> {
    use ir::{Condition, ObjectFilter as Filter, PlayerRef, TurnWindow};
    use oracle_ir_grammar::model::mtg_types::SuperType;
    use vizier_rules::IntegerComparison;
    let ([Condition::Window(window), guard] | [guard, Condition::Window(window)]) = parts else {
        return None;
    };
    let (positive, guard) = match guard {
        Condition::Not(inner) => (false, inner.as_ref()),
        guard => (true, guard),
    };
    let (timing, value, comparison, operand) = match (window, guard) {
        (TurnWindow::Combat, guard)
            if let Some((PlayerRef::DefendingPlayer, Filter::AllOf(filters), 1)) =
                control_count(guard)
                && matches!(
                    filters.as_slice(),
                    [
                        Filter::CardType(CardType::Land),
                        Filter::Supertype(SuperType::Snow)
                    ] | [
                        Filter::Supertype(SuperType::Snow),
                        Filter::CardType(CardType::Land)
                    ]
                ) =>
        {
            (
                ActivationTiming::Combat,
                ActivationConditionValue::DefendingPlayerControlsSnowLand,
                if positive {
                    IntegerComparison::GreaterThanOrEqual
                } else {
                    IntegerComparison::Equal
                },
                i64::from(positive),
            )
        }
        (
            TurnWindow::DeclareBlockers,
            Condition::Compare {
                left: ir::Expr::CountObjects(objects),
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::GreaterOrEqual,
                        value: ir::Expr::Constant(1),
                    },
            },
        ) if positive
            && matches!(objects.as_ref(), ir::ObjectSet::Matching { objects, filter: Filter::BlockingObject(ir::ObjectRef::Source) }
            if matches!(objects.as_ref(), ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: Filter::CardType(CardType::Creature),
            })) =>
        {
            (
                ActivationTiming::during_step(crate::TriggerStep::DeclareBlockers, false),
                ActivationConditionValue::SourceIsBlocked,
                IntegerComparison::GreaterThanOrEqual,
                1,
            )
        }
        _ => return None,
    };
    Some((
        timing,
        ActivationCondition {
            value,
            comparison,
            operand,
        },
    ))
}

fn snow_land_limit(limits: &ir::ActivationLimits) -> Option<crate::BasicLandType> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::SuperType;
    if !base_activation_limits(limits, false) {
        return None;
    }
    let [
        ir::Change::ActivationRule(ir::ActivationRule::MaxPerTurn(ir::Expr::CountObjects(objects))),
    ] = limits.modifiers.as_slice()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    if filters.len() != 3
        || !filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::Supertype(SuperType::Snow)))
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
    {
        return None;
    }
    let land = filters.iter().find_map(|filter| match filter {
        ObjectFilter::Subtype(subtype) => super::mechanics::basic_land_label(subtype),
        _ => None,
    })?;
    crate::BasicLandType::ALL
        .into_iter()
        .find(|kind| kind.oracle_name() == land)
}

pub(super) fn creature_power_condition(condition: &ir::Condition) -> Option<ActivationCondition> {
    if let Some(condition) = creature_power_floor(condition) {
        return Some(condition);
    }
    let ir::Condition::Compare {
        left:
            ir::Expr::Aggregate {
                objects,
                aggregation: ir::Aggregation::Sum,
                property: ir::Property::Power,
            },
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(threshold),
            },
    } = condition
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    if !controlled_creatures(filter) {
        return None;
    }
    Some(ActivationCondition {
        value: ActivationConditionValue::ActivatorCreatureTotalPower,
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        operand: u32::try_from(*threshold).ok()?.into(),
    })
}

pub(super) fn creature_power_floor(condition: &ir::Condition) -> Option<ActivationCondition> {
    use ir::{Comparison, Expr, NumberTest, ObjectFilter as Filter, PlayerRef, Property};
    let Some((PlayerRef::AbilityController, Filter::AllOf(filters), 1)) = control_count(condition)
    else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), property]
    | [property, Filter::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    let Filter::Property {
        property: Property::Power,
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(threshold),
            },
    } = property
    else {
        return None;
    };
    Some(ActivationCondition {
        value: ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(*threshold),
        comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
        operand: 1,
    })
}

pub(super) fn fixed_additional_cost(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<(ActivationSpec, AdditionalCostSpec)> {
    use ir::{CostPart, Expr::Constant, ObjectFilter, ObjectSet};
    let (payment, prefix) = cost.parts.split_last()?;
    let normalized;
    let (payment, prefix) = match (payment, prefix) {
        (
            sacrifice @ CostPart::Sacrifice {
                objects: ObjectSet::One(ir::ObjectRef::Source),
                choose: None,
            },
            [
                prior @ ..,
                additional @ (CostPart::Life(Constant(_))
                | CostPart::Discard {
                    count: Constant(1),
                    filter: ObjectFilter::Any,
                    random: false,
                }
                | CostPart::Keyword {
                    action: ir::CostKeyword::Blight,
                    amount: Some(Constant(_)),
                }),
            ],
        ) => {
            normalized = prior.iter().chain([sacrifice]).cloned().collect::<Vec<_>>();
            (additional, normalized.as_slice())
        }
        _ => (payment, prefix),
    };
    let additional = match payment {
        CostPart::Keyword {
            action: ir::CostKeyword::Blight,
            amount: Some(Constant(amount)),
        } => AdditionalCostSpec::Extension(AdditionalCostExtension::Blight(
            u16::try_from(*amount).ok().filter(|amount| *amount > 0)?,
        )),
        CostPart::Keyword {
            action: ir::CostKeyword::CollectEvidence,
            amount: Some(Constant(amount)),
        } => AdditionalCostSpec::Extension(AdditionalCostExtension::CollectEvidence(
            vizier_content_magic::EvidenceRequirement::Fixed(
                u16::try_from(*amount).ok().filter(|amount| *amount > 0)?,
            ),
        )),
        CostPart::ChangeTapState {
            selections,
            tapped: true,
            symbol: false,
        } => match tap_payment(selections) {
            Some(predicate) => AdditionalCostSpec::Exhaust(predicate),
            None => counted_creature_tap_payment(selections, true)?,
        },
        CostPart::ChangeTapState {
            selections,
            tapped: false,
            symbol: false,
        } if prefix.iter().any(is_source_untap_symbol) => {
            counted_creature_tap_payment(selections, false)?
        }
        CostPart::PutCounters(placements) => {
            let [
                ir::CounterPlacement {
                    recipients: ir::Recipients::Objects(ObjectSet::One(ir::ObjectRef::Source)),
                    kind,
                    amount: Constant(1),
                    selection: None,
                },
            ] = placements.as_slice()
            else {
                return None;
            };
            AdditionalCostSpec::PutSourceCounters {
                counter: super::permanents::counter(kind)?,
                count: 1,
            }
        }
        CostPart::Exert(ir::ObjectRef::Source) => {
            AdditionalCostSpec::Extension(AdditionalCostExtension::ExertSource)
        }
        CostPart::Discard {
            count: Constant(count),
            filter: ObjectFilter::CardType(kind),
            random: false,
        } => AdditionalCostSpec::Extension(AdditionalCostExtension::DiscardPermanentsOfType {
            count: super::spell_program::bounded_count(*count)?,
            permanent_type: super::target_move::permanent_type(kind)?,
        }),
        CostPart::Discard {
            count: Constant(1),
            filter: ObjectFilter::Any,
            random,
        } => AdditionalCostSpec::Extension(if *random {
            AdditionalCostExtension::DiscardRandomCards(1)
        } else {
            AdditionalCostExtension::DiscardChosenCard
        }),
        CostPart::Discard {
            count: Constant(1),
            filter,
            random: false,
        } => {
            use ir::{EarlierObjects, ObjectRef};
            let discard = match filter {
                ObjectFilter::Color(color) => AdditionalCostExtension::DiscardCard {
                    color: super::color(color)?,
                    nonmatching: false,
                },
                ObjectFilter::Not(inner) => {
                    let ObjectFilter::Color(color) = inner.as_ref() else {
                        return None;
                    };
                    AdditionalCostExtension::DiscardCard {
                        color: super::color(color)?,
                        nonmatching: true,
                    }
                }
                ObjectFilter::SameObject(ObjectRef::Earlier {
                    what: EarlierObjects::LastDrawn,
                    by: None,
                }) => AdditionalCostExtension::DiscardLastCardDrawnThisTurn,
                _ => return None,
            };
            AdditionalCostSpec::Extension(discard)
        }
        CostPart::Life(Constant(amount)) if u32::try_from(*amount).ok()? > 0 => {
            AdditionalCostSpec::PayLife(NumberExpr::Constant(*amount))
        }
        CostPart::Move {
            destination:
                ir::MovementDestination::Exile {
                    arrival,
                    visibility: ir::ExileVisibility::FaceUp,
                },
            selections,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            graveyard_exile_payment(selections).or_else(|| permanent_exile_payment(selections))?
        }
        CostPart::Constrained { constraints, part }
            if matches!(
                constraints.as_slice(),
                [ir::SelectionConstraint::CommonProperty(
                    ir::DistinctProperty::Owners
                )]
            ) =>
        {
            single_graveyard_exile(part)?
        }
        CostPart::Sacrifice {
            objects: ObjectSet::One(object),
            choose: None,
        } if super::attachment_damage::attached(object) => {
            AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificeAttachedCreature)
        }
        CostPart::Sacrifice {
            objects:
                ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter,
                },
            choose: Some(ir::Count::Exactly(Constant(count))),
        } => sacrifice_payment(filter, spell_program::bounded_count(*count)?)?,
        _ => return None,
    };
    Some((activation_with_additional_cost(prefix, limits)?, additional))
}

fn activation_with_additional_cost(
    prefix: &[ir::CostPart],
    limits: &ir::ActivationLimits,
) -> Option<ActivationSpec> {
    // A printed nonmana cost can stand alone with an empty mana payment.
    let zero = [ir::CostPart::Mana(vec![ir::ManaSymbol::Generic(0)])];
    fixed_activation_parts(if prefix.is_empty() { &zero } else { prefix }, limits)
}

pub(super) fn fixed_permanent_sacrifice(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<(ActivationSpec, AdditionalCostSpec)> {
    use ir::{CostPart, Count, Expr, ObjectFilter, ObjectKind, ObjectRef, ObjectSet, ZoneScope};

    let [
        prefix @ ..,
        CostPart::Sacrifice {
            choose: Some(Count::Exactly(Expr::Constant(1))),
            objects:
                ObjectSet::Zone {
                    scope: ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ObjectKind::Permanent,
                    filter,
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let (filter, another) = match filter {
        ObjectFilter::AllOf(filters) => match filters.as_slice() {
            [pool, ObjectFilter::Not(excluded)] | [ObjectFilter::Not(excluded), pool]
                if matches!(
                    excluded.as_ref(),
                    ObjectFilter::SameObject(ObjectRef::Source)
                ) =>
            {
                (pool, true)
            }
            _ => (filter, false),
        },
        _ => (filter, false),
    };
    let AdditionalCostSpec::Sacrifice(predicate) = sacrifice_payment(filter, 1)? else {
        return None;
    };
    let payment = if another {
        AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificeAnotherPermanent(
            predicate,
        ))
    } else {
        AdditionalCostSpec::Sacrifice(predicate)
    };
    Some((activation_with_additional_cost(prefix, limits)?, payment))
}

pub(super) fn controlled_permanent() -> TargetSpecPredicate {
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
        controller: crate::TargetSpecControllerRelation::SourceController,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}

fn sacrifice_payment(filter: &ir::ObjectFilter, count: u16) -> Option<AdditionalCostSpec> {
    use ir::ObjectFilter;
    if count == 1
        && let ObjectFilter::AllOf(filters) = filter
        && let [ObjectFilter::Token, ObjectFilter::Subtype(kind)]
        | [ObjectFilter::Subtype(kind), ObjectFilter::Token] = filters.as_slice()
    {
        return Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificeTokenSubtype(target_move::permanent_subtype(kind)?),
        ));
    }
    let predicate = match filter {
        ObjectFilter::Any => controlled_permanent(),
        ObjectFilter::CardType(kind) => {
            TargetSpecPredicate::PermanentTypes(vec![target_move::permanent_type(kind)?])
        }
        ObjectFilter::AnyOf(types) if types.len() > 1 => TargetSpecPredicate::PermanentTypes(
            types
                .iter()
                .map(|filter| match filter {
                    ObjectFilter::CardType(kind) => target_move::permanent_type(kind),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?,
        ),
        ObjectFilter::Subtype(kind) => {
            TargetSpecPredicate::PermanentSubtype(target_move::permanent_subtype(kind)?)
        }
        ObjectFilter::AllOf(filters) => match filters.as_slice() {
            filters if filters.len() == 3
                && filters.iter().any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Creature)))
                && filters.iter().any(|filter| matches!(filter, ObjectFilter::Not(inner) if matches!(inner.as_ref(), ObjectFilter::Token)))
                && filters.iter().any(|filter| matches!(filter, ObjectFilter::Not(inner) if matches!(inner.as_ref(), ObjectFilter::SameObject(ir::ObjectRef::Source)))) =>
            {
                let mut predicate = crate::compiler_clause_parts::creature_characteristics(
                    Vec::new(), crate::TargetSpecControllerRelation::Any,
                );
                let TargetSpecPredicate::PermanentCharacteristics { nontoken, exclude_source, .. } = &mut predicate else {
                    return None;
                };
                *nontoken = true;
                *exclude_source = true;
                predicate
            }
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::Not(tapped),
            ]
            | [
                ObjectFilter::Not(tapped),
                ObjectFilter::CardType(CardType::Creature),
            ] if matches!(tapped.as_ref(), ObjectFilter::Tapped) => {
                TargetSpecPredicate::UntappedCreatureControlledBy(
                    crate::TargetSpecControllerRelation::SourceController,
                )
            }
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::Color(color),
            ]
            | [
                ObjectFilter::Color(color),
                ObjectFilter::CardType(CardType::Creature),
            ] if !matches!(color, ir::ManaColor::Colorless) => {
                TargetSpecPredicate::PermanentTypeColors {
                    card_types: vec![crate::PermanentType::Creature],
                    colors: vec![super::color(color)?],
                }
            }
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::AnyOf(colors),
            ]
            | [
                ObjectFilter::AnyOf(colors),
                ObjectFilter::CardType(CardType::Creature),
            ] => {
                let [ObjectFilter::Color(first), ObjectFilter::Color(second)] = colors.as_slice()
                else {
                    return None;
                };
                let mut colors = vec![super::color(first)?, super::color(second)?];
                colors.sort_unstable();
                if colors[0] == colors[1] || colors.contains(&crate::ManaColor::Colorless) {
                    return None;
                }
                TargetSpecPredicate::PermanentTypeColors {
                    card_types: vec![crate::PermanentType::Creature],
                    colors,
                }
            }
            filters => snow_land_payment(filters)?,
        },
        _ => return None,
    };
    if count == 1 {
        Some(AdditionalCostSpec::Sacrifice(predicate))
    } else {
        Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::SacrificePermanents { predicate, count },
        ))
    }
}

fn single_graveyard_exile(part: &ir::CostPart) -> Option<AdditionalCostSpec> {
    use ir::{
        CostObjectSelection, EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectSet,
        PlayerSet,
    };
    let ir::CostPart::Move {
        destination:
            ir::MovementDestination::Exile {
                arrival,
                visibility: ir::ExileVisibility::FaceUp,
            },
        selections,
    } = part
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let [
        CostObjectSelection {
            choose: Some(ir::Count::Exactly(Constant(count))),
            objects:
                ObjectSet::Matching {
                    objects,
                    filter: ObjectFilter::OwnedBy(PlayerSet::All),
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: PlayerSet::All,
                zone: EventZone::Graveyard,
            },
        filter: ObjectFilter::CardType(CardType::Creature),
    } = objects.as_ref()
    else {
        return None;
    };
    Some(AdditionalCostSpec::Extension(
        AdditionalCostExtension::ExileCardsFromSingleGraveyard {
            count: spell_program::bounded_count(*count)?,
            permanent_types: vec![crate::PermanentType::Creature],
        },
    ))
}

fn graveyard_exile_payment(selections: &[ir::CostObjectSelection]) -> Option<AdditionalCostSpec> {
    use ir::{CostObjectSelection, EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectSet};
    let [CostObjectSelection { choose, objects }] = selections else {
        return None;
    };
    let (base, takes_top) = match (choose, objects) {
        (Some(ir::Count::Exactly(Constant(1))), objects) => (objects, false),
        (
            None,
            ObjectSet::Take {
                objects,
                count: Constant(1),
                from: ir::SequenceEnd::Top,
            },
        ) => (objects.as_ref(), true),
        _ => return None,
    };
    let ObjectSet::Zone {
        kind: ObjectKind::Card,
        scope:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: EventZone::Graveyard,
            },
        filter,
    } = base
    else {
        return None;
    };
    match (takes_top, filter) {
        (true, ObjectFilter::Any) => Some(AdditionalCostSpec::Extension(
            AdditionalCostExtension::ExileTopCardOfYourGraveyard,
        )),
        (false, ObjectFilter::CardType(kind)) => Some(AdditionalCostSpec::Exile(
            TargetSpecPredicate::SourceControllerZoneCards {
                zone: crate::AbilityZone::Graveyard,
                card_types: vec![target_move::permanent_type(kind)?],
            },
        )),
        _ => None,
    }
}

fn permanent_exile_payment(selections: &[ir::CostObjectSelection]) -> Option<AdditionalCostSpec> {
    use ir::{
        CostObjectSelection, ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::One,
    };
    let [
        CostObjectSelection {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
            objects,
        },
    ] = selections
    else {
        return None;
    };
    let Filter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    let ([
        Filter::CardType(kind),
        Filter::ControlledBy(One(AbilityController)),
    ]
    | [
        Filter::ControlledBy(One(AbilityController)),
        Filter::CardType(kind),
    ]) = filters.as_slice()
    else {
        return None;
    };
    Some(AdditionalCostSpec::Exile(
        TargetSpecPredicate::SourceControllerPermanentTypes(vec![target_move::permanent_type(
            kind,
        )?]),
    ))
}

fn snow_land_payment(filters: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{CardType as Type, Subtype, Supertype};
    use oracle_ir_grammar::model::mtg_types::SuperType::Snow;
    let land_type = match filters {
        [Supertype(Snow), land] | [land, Supertype(Snow)] => match land {
            Type(CardType::Land) => None,
            Subtype(subtype) => Some(crate::compiler_clause_parts::basic_land_subtype(
                target_move::permanent_subtype_label(subtype)?,
            )?),
            _ => return None,
        },
        _ => return None,
    };
    Some(crate::compiler_snow_predicate::controlled_snow_land(
        land_type,
    ))
}

pub(super) fn fixed_cost(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
) -> Option<(ActivationSpec, Option<AdditionalCostSpec>)> {
    if let Some(activation) = fixed_activation(cost, limits) {
        return Some((activation, None));
    }
    let (activation, additional) = fixed_additional_cost(cost, limits)?;
    Some((activation, Some(additional)))
}

pub(super) fn tap_payment(selections: &[ir::CostObjectSelection]) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let [
        ir::CostObjectSelection {
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: Filter::AllOf(filters),
                },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
        },
    ] = selections
    else {
        return None;
    };
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    let untapped = |filter: &Filter| matches!(filter, Filter::Not(inner) if matches!(inner.as_ref(), Filter::Tapped));
    if filters.len() == 4
        && filters.iter().any(controlled)
        && filters.iter().any(untapped)
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Land)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::Supertype(oracle_ir_grammar::model::mtg_types::SuperType::Snow)
            )
        })
    {
        return Some(crate::compiler_snow_predicate::controlled_snow_land(None));
    }
    if filters.iter().filter(|filter| controlled(filter)).count() != 1
        || filters.iter().filter(|filter| untapped(filter)).count() != 1
        || !(2..=3).contains(&filters.len())
    {
        return None;
    }
    let qualifier = filters
        .iter()
        .find(|filter| !controlled(filter) && !untapped(filter));
    if let Some(Filter::AnyOf(types)) = qualifier {
        let types = types
            .iter()
            .map(target_move::type_filter)
            .collect::<Option<Vec<_>>>()?;
        if types.len() < 2 {
            return None;
        }
        return Some(TargetSpecPredicate::SourceControllerPermanentTypes(types));
    }
    let mut predicate = controlled_permanent();
    let TargetSpecPredicate::PermanentCharacteristics {
        required_types,
        required_subtypes,
        ..
    } = &mut predicate
    else {
        return None;
    };
    match qualifier {
        None => {}
        Some(Filter::CardType(kind)) => required_types.push(target_move::permanent_type(kind)?),
        Some(Filter::Subtype(kind)) => {
            if super::mechanics::basic_land_label(kind).is_some() {
                required_types.push(PermanentType::Land);
            }
            required_subtypes.push(target_move::permanent_subtype(kind)?);
        }
        _ => return None,
    }
    Some(predicate)
}

fn counted_creature_tap_payment(
    selections: &[ir::CostObjectSelection],
    tapped: bool,
) -> Option<AdditionalCostSpec> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let [
        ir::CostObjectSelection {
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter: Filter::AllOf(filters),
                },
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
        },
    ] = selections
    else {
        return None;
    };
    if !(3..=4).contains(&filters.len())
        || (!tapped && filters.len() != 4)
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        })
        || !filters.iter().any(|filter| match filter {
            Filter::Not(inner) if tapped => matches!(inner.as_ref(), Filter::Tapped),
            Filter::Tapped => !tapped,
            _ => false,
        })
    {
        return None;
    }
    let color = if filters.len() == 4 {
        Some(filters.iter().find_map(|filter| {
            if let Filter::Color(color) = filter {
                super::color(color).filter(|color| *color != crate::ManaColor::Colorless)
            } else {
                None
            }
        })?)
    } else {
        None
    };
    let count = super::spell_program::bounded_count(*count)?;
    let mut predicate = crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        crate::TargetSpecControllerRelation::SourceController,
    );
    let TargetSpecPredicate::PermanentCharacteristics {
        required_colors, ..
    } = &mut predicate
    else {
        return None;
    };
    if let Some(color) = color {
        required_colors.push(color);
    }
    Some(AdditionalCostSpec::Extension(if tapped {
        AdditionalCostExtension::TapPermanentCount { count, predicate }
    } else {
        AdditionalCostExtension::UntapPermanentCount { count, predicate }
    }))
}
