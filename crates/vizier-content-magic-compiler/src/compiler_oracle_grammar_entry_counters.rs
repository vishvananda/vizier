//! Entry counters based on turn history or the entrant's casting payment.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    CounterKind, EffectCondition, EffectSpec, EntryCounterAmount, EntryCounterCountSpec, ManaColor,
    NumberExpr,
};

use super::{Lowered, color, permanents};

pub(super) fn prospective(counter: CounterKind, amount: &ir::Expr) -> Option<Lowered> {
    let (count, offset) = match amount {
        ir::Expr::Add(left, right) => {
            let (count, ir::Expr::Constant(offset)) = (match left.as_ref() {
                ir::Expr::Constant(_) => (right.as_ref(), left.as_ref()),
                _ => (left.as_ref(), right.as_ref()),
            }) else {
                return None;
            };
            (count, u32::try_from(*offset).ok()?)
        }
        amount => (amount, 0),
    };
    let count = prospective_count(count).or_else(|| death_count(count))?;
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::EntersWithCounters {
            counter,
            count: EntryCounterAmount::Counted { count, offset },
        }),
        "static.enters_with_counted_counters",
        "replacement.entry_counted_counters",
    ))
}

fn prospective_count(amount: &ir::Expr) -> Option<EntryCounterCountSpec> {
    use ir::{ObjectFilter as Filter, ObjectRef, PlayerRef, PlayerSet};
    let ir::Expr::CountObjects(objects) = amount else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: Filter::AllOf(filters),
    } = objects.as_ref()
    else {
        return None;
    };
    let controlled = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    let other = |filter: &Filter| {
        matches!(filter,
        Filter::Not(inner) if matches!(inner.as_ref(), Filter::SameObject(ObjectRef::Source)))
    };
    // Entry is evaluated before the new incarnation joins the battlefield.
    // Explicit "other" and a same-zone count therefore use the same query.
    if filters.iter().filter(|filter| controlled(filter)).count() != 1
        || filters.iter().filter(|filter| other(filter)).count() > 1
    {
        return None;
    }
    let mut qualifiers = filters
        .iter()
        .filter(|filter| !controlled(filter) && !other(filter));
    let first = qualifiers.next()?;
    let second = qualifiers.next();
    if qualifiers.next().is_some() {
        return None;
    }
    match (first, second) {
        (Filter::CardType(CardType::Creature), None) => Some(EntryCounterCountSpec::Creatures),
        (Filter::Subtype(subtype), None) => {
            super::target_move::permanent_subtype(subtype).map(EntryCounterCountSpec::Subtype)
        }
        (Filter::CardType(CardType::Creature), Some(qualifier))
        | (qualifier, Some(Filter::CardType(CardType::Creature))) => {
            let Filter::Counters {
                kind: Some(counter),
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            } = qualifier
            else {
                return None;
            };
            permanents::counter(counter).map(EntryCounterCountSpec::CreaturesWithCounter)
        }
        _ => None,
    }
}

fn death_count(amount: &ir::Expr) -> Option<EntryCounterCountSpec> {
    let ir::Expr::EventHistory {
        event,
        window: ir::HistoryWindow::ThisTurn,
        measure: ir::HistoryMeasure::Occurrences,
    } = amount
    else {
        return None;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::ZoneChange {
            from: Some(ir::EventZone::Battlefield),
            to: ir::EventZone::Graveyard,
            objects: ir::ObjectFilter::CardType(CardType::Creature),
        }
    )
    .then_some(EntryCounterCountSpec::CreaturesDiedThisTurn)
}

pub(super) fn conditional(mut ability: &ir::Ability) -> Option<Lowered> {
    let mut word = None;
    while let ir::Ability::WithPresentation {
        ability: inner,
        label,
        ..
    } = ability
    {
        word = word.or(label.as_deref());
        ability = inner;
    }
    let ir::Ability::Replacement {
        active: ir::ReplacementActive::SourceEntering,
        event:
            ir::ReplacementEvent::Enter {
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            },
        body,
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
    let (counter, ir::Expr::Constant(count)) = permanents::entry_counter_operands(then)? else {
        return None;
    };
    if !otherwise.instructions.is_empty() || u32::try_from(*count).is_err() {
        return None;
    }
    let (condition, syntax, mechanic) = match condition {
        condition
            if control_count(condition).is_some() && matches!(word, None | Some("Ferocious")) =>
        {
            let crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(floor) =
                super::activation_costs::creature_power_floor(condition)?.value
            else {
                return None;
            };
            (
                EffectCondition::ControllerControlsCreaturePowerAtLeast(floor),
                "static.ferocious_entry",
                "ferocious.entry",
            )
        }
        ir::Condition::Compare {
            left,
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::GreaterOrEqual,
                    value: ir::Expr::Constant(minimum),
                },
        } => guard(left, *minimum, word)?,
        _ => return None,
    };
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::Conditional {
            condition,
            effect: Box::new(EffectSpec::EntersWithCounters {
                counter,
                count: crate::EntryCounterAmount::Expression(NumberExpr::Constant(*count)),
            }),
            otherwise: None,
        }),
        syntax,
        mechanic,
    ))
}

fn guard(
    expr: &ir::Expr,
    minimum: i64,
    word: Option<&str>,
) -> Option<(EffectCondition, &'static str, &'static str)> {
    use ir::{EventSpec, EventZone, Expr, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    match (expr, minimum) {
        (
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
            1,
        ) => match event.as_ref() {
            EventSpec::ZoneChange {
                from: Some(EventZone::Battlefield),
                to: EventZone::Graveyard,
                objects: ObjectFilter::CardType(CardType::Creature),
            } => Some((
                EffectCondition::CreaturesDiedThisTurn,
                "static.morbid_entry_counters",
                match word {
                    Some("Morbid") => "morbid.entry_counters",
                    None => "death_history.entry_counters",
                    _ => return None,
                },
            )),
            EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::ControllerOf(object))),
            } if matches!(object.as_ref(), ObjectRef::EventSubject) => Some((
                EffectCondition::SourceControllerPermanentLeftBattlefieldThisTurn,
                "static.revolt_entry_counters",
                match word {
                    Some("Revolt") => "revolt.entry_counters",
                    Some("Disappear") => "disappear.entry_counters",
                    None => "departure_history.entry_counters",
                    _ => return None,
                },
            )),
            _ => None,
        },
        (
            Expr::ManaSpent {
                object: ObjectRef::Source,
                filter:
                    ir::SpentManaFilter {
                        colors,
                        snow: false,
                    },
                aggregation,
            },
            minimum,
        ) if minimum > 0 => {
            use ir::SpentManaAggregation::{Count, MaximumPerColor};
            let color = match (aggregation, colors.as_deref()) {
                (Count, Some([mana])) => {
                    Some(color(mana).filter(|color| *color != ManaColor::Colorless)?)
                }
                (MaximumPerColor, None) => None,
                _ => return None,
            };
            Some((
                EffectCondition::SpellManaSpentAtLeast {
                    color,
                    minimum: u32::try_from(minimum).ok()?,
                },
                "mana.spent.condition",
                match word {
                    Some("Adamant") => "adamant.entry",
                    None => "mana.spent.entry",
                    _ => return None,
                },
            ))
        }
        _ => None,
    }
}
