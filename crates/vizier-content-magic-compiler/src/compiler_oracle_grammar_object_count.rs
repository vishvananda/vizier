//! Lower a zone selection and its count independently of the consumer.
use std::num::NonZeroU32;

use oracle_ir_grammar::model::ir::{
    self, Expr, ObjectFilter as Filter, ObjectKind, ObjectRef, ObjectSet, PlayerRef, PlayerSet,
};

use crate::ability_spec::{
    ObjectCount, ObjectCountAmount, ObjectCountComparison, ObjectCountConsumer,
};
use crate::{
    EffectPlayer, EffectRecipient, EffectSpec, ObjectNumericValue, ObjectSetSelector,
    PermanentSetColor, PermanentType,
};
use vizier_content_magic::RegionCardType;
use vizier_content_magic::bound_library_search::NameFilter;
use vizier_rules::RegionKind;

pub(super) fn draw(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::Draw {
        players: PlayerSet::One(PlayerRef::AbilityController),
        amount,
    } = operation
    else {
        return None;
    };
    count_effect(amount, ObjectCountConsumer::Draw)
}

pub(super) fn count_effect(amount: &Expr, consumer: ObjectCountConsumer) -> Option<EffectSpec> {
    counted_effect(amount, consumer, false)
}

pub(super) fn target_mill(operation: &ir::Operation) -> Option<EffectSpec> {
    let ir::Operation::Mill { players, amount } = operation else {
        return None;
    };
    if !super::spell_program::first_player(players) {
        return None;
    }
    counted_effect(amount, ObjectCountConsumer::MillTarget, true)
}

pub(super) fn life_gain(
    players: &PlayerSet,
    amount: &Expr,
    player_target_announced: bool,
) -> Option<EffectSpec> {
    let to_target = match players {
        PlayerSet::One(PlayerRef::AbilityController) => false,
        players if player_target_announced && super::spell_program::first_player(players) => true,
        _ => return None,
    };
    counted_effect(
        amount,
        ObjectCountConsumer::GainLife { to_target },
        player_target_announced,
    )
}

fn counted_effect(
    amount: &Expr,
    consumer: ObjectCountConsumer,
    player_target_announced: bool,
) -> Option<EffectSpec> {
    let amount = count_amount(amount, false)?;
    let uses_player_target = amount.any_count(ObjectCount::uses_player_target)
        || matches!(
            consumer,
            ObjectCountConsumer::MillTarget | ObjectCountConsumer::GainLife { to_target: true }
        );
    if !amount.any_count(|_| true)
        || player_target_announced != uses_player_target
        || amount.any_count(|count| {
            matches!(count, ObjectCount::Battlefield { selection, .. }
            if selection.required_subtypes.len() > 1)
        })
    {
        return None;
    }
    Some(EffectSpec::CountedObjects { amount, consumer })
}

pub(super) fn pump(
    power: &Expr,
    toughness: &Expr,
    recipient: EffectRecipient,
) -> Option<EffectSpec> {
    let power = count_amount(power, true)?;
    let toughness = count_amount(toughness, true)?;
    let amounts = [&power, &toughness];
    if !amounts.iter().any(|amount| amount.any_count(|_| true))
        || amounts.iter().any(|amount| {
            amount.any_count(|count| {
                count.uses_player_target()
                    || matches!(count, ObjectCount::Battlefield { selection, .. }
                        if selection.required_subtypes.len() > 1)
            })
        })
    {
        return None;
    }
    Some(EffectSpec::CountedObjects {
        amount: power,
        consumer: ObjectCountConsumer::ModifyPowerToughness {
            toughness,
            recipient,
        },
    })
}

fn count_amount(amount: &Expr, signed: bool) -> Option<ObjectCountAmount> {
    Some(match amount {
        Expr::Constant(value) if signed && *value < 0 => ObjectCountAmount::Negated(Box::new(
            ObjectCountAmount::Constant(u32::try_from(value.unsigned_abs()).ok()?),
        )),
        Expr::Constant(value) => ObjectCountAmount::Constant(u32::try_from(*value).ok()?),
        Expr::CountObjects(objects) => ObjectCountAmount::Count(Box::new(zone_count(objects)?)),
        Expr::Add(left, right) => ObjectCountAmount::Add(
            Box::new(count_amount(left, signed)?),
            Box::new(count_amount(right, signed)?),
        ),
        Expr::Divide {
            numerator,
            denominator,
            rounding,
        } => {
            let Expr::Constant(divisor) = denominator.as_ref() else {
                return None;
            };
            let divisor = NonZeroU32::new(u32::try_from(*divisor).ok()?)?;
            let numerator = count_amount(numerator, signed)?;
            if divisor.get() == 1 {
                return Some(numerator);
            }
            ObjectCountAmount::Divided {
                numerator: Box::new(numerator),
                divisor,
                rounding: lower_rounding(rounding),
            }
        }
        Expr::Multiply(left, right) => match (left.as_ref(), right.as_ref()) {
            (Expr::Constant(0), _) | (_, Expr::Constant(0)) => ObjectCountAmount::Constant(0),
            (Expr::Constant(factor), amount) | (amount, Expr::Constant(factor)) => {
                let negative = *factor < 0;
                if negative && !signed {
                    return None;
                }
                let amount = count_amount(amount, signed)?;
                let factor = NonZeroU32::new(u32::try_from(factor.unsigned_abs()).ok()?)?;
                let scaled = if factor.get() == 1 {
                    amount
                } else {
                    ObjectCountAmount::Scaled(Box::new(amount), factor)
                };
                if negative {
                    ObjectCountAmount::Negated(Box::new(scaled))
                } else {
                    scaled
                }
            }
            _ => return None,
        },
        _ => return None,
    })
}

pub(super) fn lower_rounding(rounding: &ir::Rounding) -> vizier_rules::IntegerDivisionRounding {
    match rounding {
        ir::Rounding::Down => vizier_rules::IntegerDivisionRounding::Floor,
        ir::Rounding::Up => vizier_rules::IntegerDivisionRounding::Ceiling,
    }
}

pub(super) fn count(amount: &Expr) -> Option<ObjectCount> {
    let Expr::CountObjects(objects) = amount else {
        return None;
    };
    zone_count(objects)
}

fn zone_count(objects: &ObjectSet) -> Option<ObjectCount> {
    if let Some((result, selection)) = transition_before(objects) {
        return Some(ObjectCount::TransitionBefore {
            result,
            selection: Box::new(selection),
        });
    }
    let ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = objects
    else {
        return None;
    };
    match (scope, kind) {
        (ir::ZoneScope::Shared(ir::EventZone::Battlefield), ObjectKind::Permanent) => {
            let mut selection = crate::compiler_object_set::battlefield_selector();
            let mut comparison = None;
            let mut names = None;
            apply_filter(filter, &mut selection, &mut comparison, &mut names)?;
            Some(ObjectCount::Battlefield {
                selection,
                comparison,
                names,
            })
        }
        (
            ir::ZoneScope::Players {
                players: PlayerSet::One(PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
            ObjectKind::Card,
        ) => {
            let filters = RegionFilters::lower(filter)?;
            (!filters.owned_by_controller).then_some(ObjectCount::PlayerCards {
                region: RegionKind::Graveyard,
                owner: EffectPlayer::AbilityController,
                card_types: filters.types.unwrap_or_default(),
                names: filters.names,
            })
        }
        (
            ir::ZoneScope::Players {
                players: PlayerSet::All,
                zone: ir::EventZone::Graveyard,
            },
            ObjectKind::Card,
        ) => {
            let filters = RegionFilters::lower(filter)?;
            Some(ObjectCount::AllGraveyardCards {
                card_types: filters.types.unwrap_or_default(),
                owned_by_controller: filters.owned_by_controller,
                names: filters.names,
            })
        }
        (
            ir::ZoneScope::Players {
                players: PlayerSet::One(PlayerRef::AbilityController),
                zone: ir::EventZone::Hand,
            },
            ObjectKind::Card,
        ) if matches!(filter, Filter::Any) => Some(ObjectCount::ControllerHandSize),
        (
            ir::ZoneScope::Players {
                players,
                zone: ir::EventZone::Library,
            },
            ObjectKind::Card,
        ) if matches!(filter, Filter::Any) => {
            let owner = match players {
                PlayerSet::One(PlayerRef::AbilityController) => EffectPlayer::AbilityController,
                players if super::spell_program::first_player(players) => EffectPlayer::Target,
                _ => return None,
            };
            Some(ObjectCount::PlayerCards {
                region: RegionKind::Library,
                owner,
                card_types: Vec::new(),
                names: None,
            })
        }
        (ir::ZoneScope::Shared(ir::EventZone::Exile), ObjectKind::Card) => {
            let filters = RegionFilters::lower(filter)?;
            Some(ObjectCount::SharedCards {
                region: RegionKind::Exile,
                card_types: filters.types.unwrap_or_default(),
                owned_by_controller: filters.owned_by_controller,
                names: filters.names,
            })
        }
        _ => None,
    }
}

fn transition_before(objects: &ObjectSet) -> Option<(u32, ObjectSetSelector)> {
    let (receipt, filter) = match objects {
        ObjectSet::Matching { objects, filter } => (objects.as_ref(), filter),
        receipt => (receipt, &Filter::Any),
    };
    let ObjectSet::Transition {
        result,
        phase: ir::ObjectPhase::Before,
    } = receipt
    else {
        return None;
    };
    Some((result.0, simple_selection(filter)?))
}

pub(super) fn simple_selection(filter: &Filter) -> Option<ObjectSetSelector> {
    let mut selection = crate::compiler_object_set::battlefield_selector();
    let mut comparison = None;
    let mut names = None;
    apply_filter(filter, &mut selection, &mut comparison, &mut names)?;
    (comparison.is_none() && names.is_none() && selection.required_subtypes.len() <= 1)
        .then_some(selection)
}

#[derive(Default)]
struct RegionFilters {
    types: Option<Vec<RegionCardType>>,
    names: Option<NameFilter>,
    owned_by_controller: bool,
}

impl RegionFilters {
    fn lower(filter: &Filter) -> Option<Self> {
        let mut filters = Self::default();
        filters.apply(filter)?;
        Some(filters)
    }

    fn apply(&mut self, filter: &Filter) -> Option<()> {
        if self.names.is_none()
            && let Some(names) = super::object_name_filter(filter)
        {
            self.names = Some(names);
            return Some(());
        }
        match filter {
            Filter::Any => {}
            Filter::AllOf(filters) => {
                for filter in filters {
                    self.apply(filter)?;
                }
            }
            Filter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController)) => {
                self.owned_by_controller = true;
            }
            _ if self.types.is_none() => self.types = Some(card_types(filter)?),
            _ => return None,
        }
        Some(())
    }
}

fn card_types(filter: &Filter) -> Option<Vec<RegionCardType>> {
    let alternatives = match filter {
        Filter::Any => return Some(Vec::new()),
        Filter::AnyOf(alternatives) if !alternatives.is_empty() => alternatives.as_slice(),
        other => std::slice::from_ref(other),
    };
    let mut types = alternatives
        .iter()
        .map(|alternative| {
            let Filter::CardType(kind) = alternative else {
                return None;
            };
            super::search::region_card_type(kind)
        })
        .collect::<Option<Vec<_>>>()?;
    types.sort_unstable_by_key(|kind| kind.runtime_bit());
    types.dedup();
    Some(types)
}

pub(super) fn single_graveyard_type(amount: &Expr) -> Option<PermanentType> {
    let ObjectCount::PlayerCards {
        region: RegionKind::Graveyard,
        owner: EffectPlayer::AbilityController,
        card_types,
        names: None,
    } = count(amount)?
    else {
        return None;
    };
    let [RegionCardType::Permanent(kind)] = card_types.as_slice() else {
        return None;
    };
    Some(*kind)
}

fn apply_filter(
    filter: &Filter,
    selection: &mut ObjectSetSelector,
    numeric: &mut Option<ObjectCountComparison>,
    names: &mut Option<NameFilter>,
) -> Option<()> {
    if names.is_none()
        && let Some(filter) = super::object_name_filter(filter)
    {
        *names = Some(filter);
        return Some(());
    }
    match filter {
        Filter::Any => {}
        Filter::AllOf(filters) => {
            for filter in filters {
                apply_filter(filter, selection, numeric, names)?;
            }
        }
        Filter::CardType(kind) if selection.permanent_types.is_empty() => {
            selection
                .permanent_types
                .push(super::target_move::permanent_type(kind)?);
        }
        Filter::AnyOf(filters) if selection.permanent_types.is_empty() && !filters.is_empty() => {
            selection.permanent_types = filters
                .iter()
                .map(|filter| {
                    let Filter::CardType(kind) = filter else {
                        return None;
                    };
                    super::target_move::permanent_type(kind)
                })
                .collect::<Option<_>>()?;
            selection
                .permanent_types
                .sort_unstable_by_key(|kind| kind.runtime_bit());
            selection.permanent_types.dedup();
        }
        Filter::Subtype(subtype) => {
            selection
                .required_subtypes
                .push(super::target_move::permanent_subtype(subtype)?);
        }
        Filter::Color(color) if selection.color.is_none() => {
            selection.color = Some(PermanentSetColor::Constant(super::color(color)?));
        }
        Filter::ControlledBy(players) if selection.controller.is_none() => {
            selection.controller = Some(match players {
                PlayerSet::One(PlayerRef::AbilityController) => EffectRecipient::AbilityController,
                PlayerSet::OpponentsOf(PlayerRef::AbilityController) => {
                    EffectRecipient::OpponentsOfAbilityController
                }
                PlayerSet::One(player) if super::search::is_targeted_player(player) => {
                    EffectRecipient::Target
                }
                _ => return None,
            });
        }
        Filter::IsCard => selection.nontoken = true,
        Filter::Tapped if selection.tapped.is_none() => selection.tapped = Some(true),
        Filter::Not(negated) => match negated.as_ref() {
            Filter::SameObject(ObjectRef::Source) => selection.exclude_source = true,
            Filter::Token => selection.nontoken = true,
            Filter::Tapped if selection.tapped.is_none() => selection.tapped = Some(false),
            _ => return None,
        },
        Filter::Property {
            property,
            test:
                ir::NumberTest::Compare {
                    comparison,
                    value: Expr::Constant(value),
                },
        } if numeric.is_none() => {
            *numeric = Some(ObjectCountComparison {
                property: match property {
                    ir::Property::ManaValue => ObjectNumericValue::ManaValue,
                    ir::Property::Power => ObjectNumericValue::Power,
                    _ => return None,
                },
                comparison: super::integer_comparison(comparison)?,
                value: *value,
            });
        }
        _ => return None,
    }
    Some(())
}
