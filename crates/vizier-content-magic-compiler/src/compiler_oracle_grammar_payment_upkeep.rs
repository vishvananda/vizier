//! Optional payments whose effect follows a source entry or upkeep.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::{
    EffectSpec, ResolutionNumberExpression, ResolutionPaymentCostSpec,
    ResolutionPaymentOutcome::{Declined, Paid},
    TriggerControllerScope, TriggerStep, compiler_resolution_selection, compiler_triggers,
};

use super::{
    Lowered, first_target, is_source_entry, mechanics, payment, single_operation, single_target,
    target_domain, unannounced,
};

use ir::{
    Expr::Constant, Instruction, ObjectFilter as Filter, ObjectRef::Source, ObjectSet, Operation,
    PlayerRef::AbilityController, PlayerSet::One,
};

#[path = "compiler_oracle_grammar_any_player_upkeep.rs"]
mod any_player;
#[path = "compiler_oracle_grammar_batch_payment.rs"]
mod batch_payment;
#[path = "compiler_oracle_grammar_each_player_damage_payment.rs"]
mod each_player_damage;
#[path = "compiler_oracle_grammar_upkeep_opponent_control.rs"]
mod opponent_control;

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: super::Source<'_>,
) -> Option<Lowered> {
    if unannounced(announcement)
        && let Some(lowered) = batch_payment::lower(event, body)
            .or_else(|| any_player::lower(event, body))
            .or_else(|| opponent_control::lower(event, body))
            .or_else(|| each_player_damage::lower(event, body))
    {
        return Some(lowered);
    }
    if unannounced(announcement)
        && let Some(lowered) = staged_counter_payment(event, &body.instructions)
            .or_else(|| sacrifice_land_damage(event, &body.instructions))
    {
        return Some(lowered);
    }
    let (AbilityController, cost, outcome, branch) = payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    if is_source_entry(event) && unannounced(announcement) && outcome == Declined {
        let (count, objects) = payment::selected_sacrifice(cost)?;
        if payment::battlefield_type(objects)? == crate::PermanentType::Creature
            && matches!(
                single_operation(branch)?,
                Operation::Sacrifice {
                    players: One(AbilityController),
                    objects: ObjectSet::One(Source),
                    choose: None,
                }
            )
        {
            return Some(compiler_triggers::entry_unless_creatures_sacrificed(count));
        }
        return None;
    }
    if !matches!(
        event,
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: One(AbilityController),
        }
    ) {
        return None;
    }
    match (outcome, unannounced(announcement)) {
        (Declined, true) => declined(cost, branch),
        (Paid, true) => {
            let operation = single_operation(branch)?;
            if let Some(lowered) = counter_quantity(&body.instructions, cost, operation, source) {
                return Some(lowered);
            }
            if !source_tap(operation, false) {
                return None;
            }
            let (count, subtype) = payment::basic_land_sacrifice(cost)?;
            Some(compiler_triggers::upkeep_sacrifice_lands_to_untap(
                count, subtype,
            ))
        }
        (Paid, false) => opponent_untap(announcement, cost, branch),
        (Declined, false) => None,
    }
}

fn sacrifice_land_damage(event: &ir::EventSpec, instructions: &[Instruction]) -> Option<Lowered> {
    use ir::{Condition, Count, EventSpec, ObjectPhase, ObjectRef, Recipients, TurnPoint};
    if !matches!(
        event,
        EventSpec::Turn {
            point: TurnPoint::UpkeepBegins,
            players: One(AbilityController)
        }
    ) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Sacrifice {
                    objects,
                    players: One(AbilityController),
                    choose: Some(Count::AsManyAsCan(Constant(1))),
                },
            result: sacrifice,
        },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object:
                        ObjectRef::Result {
                            result,
                            phase: ObjectPhase::Before,
                            index: 0,
                        },
                    filter: Filter::Subtype(subtype),
                },
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    if sacrifice.0 != result.0
        || !otherwise.instructions.is_empty()
        || payment::battlefield_type(objects)? != crate::PermanentType::Land
    {
        return None;
    }
    let Operation::DealDamage {
        source: Source,
        recipients: Recipients::Players(One(AbilityController)),
        amount: Constant(amount),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = single_operation(then)?
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0).then_some(())?;
    Some(
        compiler_triggers::resolution_object::sacrifice_land_conditional_damage(
            mechanics::land_label(subtype)?.to_owned(),
            *amount,
        ),
    )
}

fn counter_quantity(
    instructions: &[Instruction],
    cost: &ir::Cost,
    operation: &Operation,
    source: super::Source<'_>,
) -> Option<Lowered> {
    let Instruction::Effect { result, .. } = instructions.first()? else {
        return None;
    };
    let variable = 1;
    let amount = ResolutionNumberExpression::ResolutionVariable { variable };
    let (cost, effect) = match cost.parts.as_slice() {
        [ir::CostPart::RemoveCounters { removals }] => {
            let [
                ir::CounterRemoval {
                    player: AbilityController,
                    recipients: ir::Recipients::Objects(ObjectSet::One(Source)),
                    kind: Some(kind),
                    amount: ir::CounterAmount::Count(ir::Count::AnyNumber),
                    selection: None,
                },
            ] = removals.as_slice()
            else {
                return None;
            };
            (
                ResolutionPaymentCostSpec::SourceCounters {
                    counter: super::permanents::counter(kind)?,
                    amount: amount.clone(),
                },
                paid_counter_reward(operation, result, amount, source.clause)?,
            )
        }
        [
            ir::CostPart::Move {
                selections,
                destination,
            },
        ] => (
            created_token_exile(selections, destination, variable)?,
            fixed_payment_reward(operation)
                .or_else(|| source_counters_from_moved_objects(operation, result, amount))?,
        ),
        _ => return None,
    };
    crate::compiler_source_counters::payment::pay_for_effect(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        cost,
        effect,
    )
}

fn paid_counter_reward(
    operation: &Operation,
    result: &ir::ResultId,
    amount: ResolutionNumberExpression,
    clause: Option<&str>,
) -> Option<EffectSpec> {
    if let Some(effect) = fixed_payment_reward(operation) {
        return Some(effect);
    }
    if let Some((counter, receipt)) = source_counter_placement(operation) {
        return paid_counters_removed(receipt, result).then_some(
            EffectSpec::ChangeSourceCounters {
                counter,
                amount,
                maximum: None,
            },
        );
    }
    let (tokens, false) = super::tokens::token_batch(operation)? else {
        return None;
    };
    if !paid_counters_removed(&tokens.amount, result) {
        return None;
    }
    let ir::TokenRecipe::Defined(definition) = &tokens.recipe else {
        return None;
    };
    matches!(tokens.words, ir::TokenWords::CreatingEffect).then_some(())?;
    Some(EffectSpec::CreateToken {
        count: amount,
        token: super::tokens::creature(definition, clause)?,
    })
}

fn paid_counters_removed(receipt: &ir::Expr, result: &ir::ResultId) -> bool {
    matches!(receipt, ir::Expr::PaidCountersRemoved {
        payment: ir::PaymentRef::Resolution(payment),
        component,
    } if payment.0 == result.0 && component.as_slice() == [0])
}

fn fixed_payment_reward(operation: &Operation) -> Option<EffectSpec> {
    if let Operation::GainLife {
        players: One(AbilityController),
        amount: Constant(amount),
    } = operation
    {
        return (*amount > 0).then_some(EffectSpec::TriggerPlayerChange {
            effect: crate::TriggerEffect::GainLife {
                player: crate::TriggerPlayer::AbilityController,
                amount: *amount,
            },
        });
    }
    let (ObjectSet::One(Source), counter, amount) = super::counters::placement(operation)? else {
        return None;
    };
    Some(EffectSpec::ChangeSourceCounters {
        counter,
        amount: ResolutionNumberExpression::Constant(amount),
        maximum: None,
    })
}

fn created_token_exile(
    selections: &[ir::CostObjectSelection],
    destination: &ir::MovementDestination,
    quantity_variable: u16,
) -> Option<ResolutionPaymentCostSpec> {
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
                ObjectSet::Zone {
                    kind: ir::ObjectKind::Permanent,
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    filter,
                },
        },
    ] = selections
    else {
        return None;
    };
    if !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !super::token_events::created_source_tokens(filter)
    {
        return None;
    }
    Some(ResolutionPaymentCostSpec::MoveSelectedPermanents {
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
        },
        quantity_variable,
        minimum: 0,
        maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        exact_source_counter: None,
    })
}

fn source_counters_from_moved_objects(
    operation: &Operation,
    result: &ir::ResultId,
    amount: ResolutionNumberExpression,
) -> Option<EffectSpec> {
    let (counter, ir::Expr::CountObjects(objects)) = source_counter_placement(operation)? else {
        return None;
    };
    if !matches!(objects.as_ref(), ObjectSet::CostObjects {
        payment: ir::PaymentRef::Resolution(payment),
        component,
        phase: ir::ObjectPhase::Before,
        view: ir::CostObjectView::Performed,
    } if payment.0 == result.0 && component.as_slice() == [0])
    {
        return None;
    }
    Some(EffectSpec::ChangeSourceCounters {
        counter,
        amount,
        maximum: None,
    })
}

fn source_counter_placement(operation: &Operation) -> Option<(crate::CounterKind, &ir::Expr)> {
    let Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [
        ir::CounterPlacement {
            recipients: ir::Recipients::Objects(ObjectSet::One(Source)),
            kind,
            amount,
            selection: None,
        },
    ] = placements.as_slice()
    else {
        return None;
    };
    Some((super::permanents::counter(kind)?, amount))
}

fn staged_counter_payment(event: &ir::EventSpec, steps: &[Instruction]) -> Option<Lowered> {
    use crate::{EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerStep};
    use ir::{Condition, CostPart, Expr, ObjectRef, Recipients, TurnPoint};
    let ir::EventSpec::Turn {
        point,
        players: One(AbilityController),
    } = event
    else {
        return None;
    };
    let step = match point {
        TurnPoint::UpkeepBegins => TriggerStep::Upkeep,
        TurnPoint::DrawStepBegins => TriggerStep::Draw,
        _ => return None,
    };
    let [
        Instruction::Effect {
            operation: prep, ..
        },
        Instruction::Effect {
            operation:
                Operation::PayCost {
                    player: AbilityController,
                    optional: true,
                    cost,
                },
            result,
        },
        Instruction::If {
            condition: Condition::PaymentChosen(paid),
            then,
            otherwise,
        },
    ] = steps
    else {
        return None;
    };
    let (ObjectSet::One(ObjectRef::Source), counter, 1) = super::counters::placement(prep)? else {
        return None;
    };
    let [
        CostPart::Repeated {
            part,
            times:
                Expr::CountCounters {
                    recipients,
                    kind: Some(paid_kind),
                    information: ir::Information::CurrentOrLastKnown,
                },
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let CostPart::Mana(symbols) = part.as_ref() else {
        return None;
    };
    if result.0 != paid.0
        || symbols.is_empty()
        || symbols
            .iter()
            .any(|symbol| matches!(symbol, ir::ManaSymbol::X))
        || super::permanents::counter(paid_kind)? != counter
        || !matches!(
            recipients.as_ref(),
            Recipients::Objects(ObjectSet::One(Source))
        )
        || !matches!(
            single_operation(otherwise)?,
            Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(Source),
                choose: None,
            }
        )
        || !matches!(super::mass_damage::source_counter_damage(single_operation(then)?)?,
            EffectSpec::SetChangeBySourceCounters { counter: dealt, .. } if dealt == counter)
    {
        return None;
    }
    let trigger = crate::ability_spec::step_trigger_spec(
        step,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    Some(crate::compiler_staged_counter_payment::staged_payment(
        trigger,
        super::super::casting::parsed_mana_symbols(symbols)?,
        counter,
    ))
}

fn source_tap(operation: &Operation, tapped: bool) -> bool {
    matches!(operation, Operation::SetTapped {objects: ObjectSet::One(Source), tapped: value}
        if *value == tapped)
}

fn controller_damage(operation: &Operation) -> Option<i64> {
    let Operation::DealDamage {
        source: Source,
        amount: Constant(amount),
        recipients: ir::Recipients::Players(One(AbilityController)),
        preventable: true,
        rider: None,
        additional: additional_damage,
    } = operation
    else {
        return None;
    };
    if !additional_damage.is_empty() {
        return None;
    }
    (*amount > 0).then_some(*amount)
}

fn declined(cost: &ir::Cost, branch: &ir::Program) -> Option<Lowered> {
    if let [
        ir::CostPart::Mill {
            count: Constant(count),
        },
    ] = cost.parts.as_slice()
        && matches!(
            single_operation(branch)?,
            Operation::Sacrifice {
                players: One(AbilityController),
                objects: ObjectSet::One(Source),
                choose: None,
            }
        )
    {
        return compiler_triggers::sacrifice_unless_mill(u16::try_from(*count).ok()?);
    }
    let [Instruction::Effect { operation, result }, followup] = branch.instructions.as_slice()
    else {
        return None;
    };
    if source_tap(operation, true) {
        let Instruction::Effect { operation, .. } = followup else {
            return None;
        };
        let (1, objects) = payment::selected_sacrifice(cost)? else {
            return None;
        };
        return Some(compiler_triggers::upkeep_optional_sacrifice_or_tap_damage(
            payment::battlefield_type(objects)?,
            controller_damage(operation)?,
        ));
    }
    let Instruction::If {
        condition,
        then,
        otherwise,
    } = followup
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    let ir::Condition::Compare {
        left,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: Constant(0),
            },
    } = condition
    else {
        return None;
    };
    if let Operation::Destroy {
        objects: ObjectSet::One(Source),
        regeneration: true,
    } = operation
    {
        let ir::Expr::CountObjects(objects) = left else {
            return None;
        };
        if matches!(objects.as_ref(), ObjectSet::Transition { result: destroyed, phase: ir::ObjectPhase::After }
            if destroyed.0 == result.0)
        {
            return Some(
                compiler_triggers::upkeep_destroy_damage::destroy_unless_paid(
                    mechanics::fixed_mana(cost)?,
                    controller_damage(single_operation(then)?)?,
                ),
            );
        }
        return None;
    }
    damage_then_tap(cost, controller_damage(operation)?, result, left, then)
}

fn damage_then_tap(
    cost: &ir::Cost,
    amount: i64,
    damage: &ir::ResultId,
    left: &ir::Expr,
    then: &ir::Program,
) -> Option<Lowered> {
    let ir::Expr::CountPlayers(ir::PlayerSet::Intersection(players)) = left else {
        return None;
    };
    if !matches!(players.as_slice(), [ir::PlayerSet::DamagedBy(result), One(AbilityController)]
        | [One(AbilityController), ir::PlayerSet::DamagedBy(result)] if result.0 == damage.0)
        || !source_tap(single_operation(then)?, true)
    {
        return None;
    }
    if matches!(
        cost.parts.as_slice(),
        [ir::CostPart::Discard {
            count: Constant(1),
            filter: Filter::Any,
            random: false,
        }]
    ) {
        return Some(compiler_resolution_selection::upkeep_discard_or_damage(
            amount,
        ));
    }
    let (
        1,
        ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: Filter::AllOf(filters),
        },
    ) = payment::selected_sacrifice(cost)?
    else {
        return None;
    };
    matches!(filters.as_slice(), [Filter::CardType(CardType::Creature), Filter::Not(other)]
        | [Filter::Not(other), Filter::CardType(CardType::Creature)]
        if matches!(other.as_ref(), Filter::SameObject(Source)))
    .then(|| compiler_resolution_selection::upkeep_sacrifice_other_or_damage(amount))
}

fn opponent_untap(
    announcement: &ir::Announcement,
    cost: &ir::Cost,
    branch: &ir::Program,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let opponent = |filter: &Filter| {
        matches!(
            filter,
            Filter::ControlledBy(ir::PlayerSet::OpponentsOf(AbilityController))
        )
    };
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || filters.len() != 3
        || !filters.iter().any(opponent)
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        || !filters
            .iter()
            .any(|filter| matches!(filter, Filter::Tapped))
        || !source_tap(single_operation(branch)?, false)
    {
        return None;
    }
    let [
        ir::CostPart::ChangeTapState {
            selections,
            symbol: false,
            tapped: false,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [
        ir::CostObjectSelection {
            objects,
            choose: None,
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    first_target(objects).then(|| {
        (
            compiler_triggers::upkeep_untap_target_and_source(),
            "trigger.upkeep_may_untap_target_and_source",
            "trigger.resolution_optional_target_and_source_untap",
        )
    })
}

#[cfg(test)]
mod receipt_tests {
    use super::*;
    use oracle_ir::counter::CounterKind;

    #[test]
    fn source_counter_reward_reads_only_the_current_payments_counter_receipt() {
        let result = ir::ResultId(2);
        let count = ResolutionNumberExpression::ResolutionVariable { variable: 1 };
        let effect = |receipt| {
            paid_counter_reward(
                &Operation::PutCounters {
                    placements: vec![ir::CounterPlacement {
                        recipients: ir::Recipients::Objects(ObjectSet::One(Source)),
                        kind: CounterKind::PowerToughness(1, 1),
                        amount: receipt,
                        selection: None,
                    }],
                },
                &result,
                count.clone(),
                None,
            )
        };
        let paid = |id, component| ir::Expr::PaidCountersRemoved {
            payment: ir::PaymentRef::Resolution(ir::ResultId(id)),
            component: vec![component],
        };
        assert_eq!(
            effect(paid(2, 0)),
            Some(EffectSpec::ChangeSourceCounters {
                counter: crate::CounterKind::PlusOnePlusOne,
                amount: count.clone(),
                maximum: None,
            })
        );
        assert_eq!(effect(paid(3, 0)), None);
        assert_eq!(effect(paid(2, 1)), None);
        assert_eq!(effect(ir::Expr::EventAmount), None);
    }
}
