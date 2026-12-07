//! Draw replacements with validated event subjects and ordered branches.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use super::{Lowered, payment::optional_payment_branches, without_presentation};
use ir::{
    Condition, EventChange, Expr, Instruction, ObjectFilter, ObjectSet, Operation,
    PlayerRef::{self, AbilityController, EventSubject},
    PlayerSet::{self, One},
    Program, ReplacedPlayerEvent,
};

pub(super) fn lower(ability: &ir::Ability) -> Option<Lowered> {
    let ability = without_presentation(ability);
    if let ir::Ability::Activated {
        origin: ir::ActivationOrigin::Ordinary,
        cost,
        limits,
        announcement,
        body,
    } = ability
    {
        return activated_draw_replacement(cost, limits, announcement, body);
    }
    let ir::Ability::Replacement {
        active: ir::ReplacementActive::Battlefield,
        event: ir::ReplacementEvent::Player { event, players },
        body,
    } = ability
    else {
        return None;
    };
    if matches!(
        (event, players),
        (ReplacedPlayerEvent::BeginDrawStep, One(AbilityController))
    ) {
        return skip_draw_step_gain_life(body);
    }
    let instructions = after_cancel(&body.instructions)?;
    match (event, players) {
        (ReplacedPlayerEvent::Draw, One(AbilityController)) => reveal_creature(instructions),
        (ReplacedPlayerEvent::Draw, PlayerSet::All) => revealed_draw_denial(instructions),
        (ReplacedPlayerEvent::DrawInDrawStep, One(AbilityController)) => {
            optional_draw_step(instructions)
        }
        _ => None,
    }
}

fn skip_draw_step_gain_life(body: &Program) -> Option<Lowered> {
    use crate::ResolutionPaymentOutcome::Paid;
    let (AbilityController, cost, Paid, paid) =
        super::payment::optional_payment(&body.instructions)?
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !after_cancel(&body.instructions)?.is_empty() {
        return None;
    }
    let Operation::GainLife {
        players: One(AbilityController),
        amount: Expr::Constant(amount),
    } = super::single_operation(paid)?
    else {
        return None;
    };
    (*amount > 0)
        .then(|| crate::compiler_static_replacement::optional_skip_draw_step_gain_life(*amount))
}

fn activated_draw_replacement(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &Program,
) -> Option<Lowered> {
    use super::{base_activation_limits, single_operation, unannounced};
    if !unannounced(announcement) || !base_activation_limits(limits, false) {
        return None;
    }
    let Operation::CreateReplacement {
        event:
            ir::ReplacementEvent::Player {
                event: ReplacedPlayerEvent::Draw,
                players: One(AbilityController),
            },
        duration: ir::Duration::EndOfTurn,
        limit: ir::ReplacementLimit::NextOccurrence,
        body,
    } = single_operation(body)?
    else {
        return None;
    };
    let instructions = after_cancel(&body.instructions)?;
    match limits.modifiers.as_slice() {
        [] => activated_wish(cost, limits, instructions),
        [ir::Change::ActivationRule(ir::ActivationRule::XNotZero)] => {
            activated_library_selection(cost, instructions)
        }
        _ => None,
    }
}

fn activated_wish(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    instructions: &[Instruction],
) -> Option<Lowered> {
    let [
        Instruction::Effect {
            operation:
                Operation::Wish {
                    actor: One(AbilityController),
                    filter: ObjectFilter::Any,
                    reveal: false,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let activation = super::activation::fixed_activation(cost, limits)?;
    (activation.taps_source
        && activation.source_disposition == crate::ActivationSourceDisposition::Exile)
        .then(|| crate::compiler_draw_replacement::outside_game_draw(activation))
}

fn activated_library_selection(cost: &ir::Cost, instructions: &[Instruction]) -> Option<Lowered> {
    use ir::{CardOrder, Count, EventZone::Library, SequenceEnd, ZoneScope};
    let [ir::CostPart::Mana(symbols), ir::CostPart::TapSymbol] = cost.parts.as_slice() else {
        return None;
    };
    if !matches!(symbols.as_slice(), [ir::ManaSymbol::X]) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::LookAt {
                    player: AbilityController,
                    objects:
                        ObjectSet::Take {
                            objects: library,
                            count: Expr::AnnouncedX,
                            from: SequenceEnd::Top,
                        },
                },
            result: observed,
        },
        Instruction::Effect {
            operation:
                Operation::ChooseObjects {
                    player: AbilityController,
                    objects:
                        ObjectSet::InZone {
                            objects: selectable,
                            zone: Library,
                        },
                    count: Count::AsManyAsCan(Expr::Constant(1)),
                    constraints,
                },
            result: selected,
        },
        Instruction::Effect {
            operation:
                Operation::ReorderLibrary {
                    chooser: AbilityController,
                    library_owner: AbilityController,
                    objects:
                        ObjectSet::InZone {
                            objects: remaining,
                            zone: Library,
                        },
                    end: SequenceEnd::Bottom,
                    order: CardOrder::Random,
                },
            ..
        },
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount: Expr::Constant(1),
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let is_observed = |objects: &ObjectSet| matches!(objects, ObjectSet::Observed(result) if result.0 == observed.0);
    let ObjectSet::Difference { objects, excluding } = remaining.as_ref() else {
        return None;
    };
    let excluded = match excluding.as_ref() {
        ObjectSet::Union(parts) if parts.len() == 1 => &parts[0],
        objects => objects,
    };
    if !matches!(
        library.as_ref(),
        ObjectSet::Zone {
            scope: ZoneScope::Players {
                zone: Library,
                players: One(AbilityController)
            },
            kind: ir::ObjectKind::Card,
            filter: ObjectFilter::Any,
        }
    ) || !constraints.is_empty()
        || !is_observed(selectable)
        || !is_observed(objects)
        || !matches!(excluded, ObjectSet::Selected(result) if result.0 == selected.0)
    {
        return None;
    }
    // The library-selection replacement's activation proposal enforces minimum X of one.
    Some(crate::compiler_draw_replacement::library_selection_draw(
        crate::ability_spec::ordinary_activation(
            crate::ManaCostExpr {
                symbols: vec![crate::ManaSymbol::Variable],
            },
            true,
        ),
    ))
}

fn reveal_creature(instructions: &[Instruction]) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result,
            operation: Operation::Reveal { objects },
        },
        Instruction::If {
            condition:
                Condition::Compare {
                    left: Expr::CountObjects(matches),
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::GreaterOrEqual,
                            value: Expr::Constant(1),
                        },
                },
            then,
            otherwise,
        },
    ] = instructions
    else {
        return None;
    };
    let ObjectSet::Matching {
        objects: observed,
        filter: ObjectFilter::CardType(CardType::Creature),
    } = matches.as_ref()
    else {
        return None;
    };
    (matches!(observed.as_ref(), ObjectSet::Observed(id) if id.0 == result.0)
        && is_library_top(objects, &AbilityController)
        && buries_top(then, &AbilityController, result)
        && draws_one(otherwise, &AbilityController))
    .then(crate::compiler_static_replacement::draw_reveal_top_creature)
}

fn revealed_draw_denial(instructions: &[Instruction]) -> Option<Lowered> {
    let [
        Instruction::Effect {
            result,
            operation: Operation::Reveal { objects },
        },
        payment @ ..,
    ] = instructions
    else {
        return None;
    };
    let (payer, cost, paid, declined) = optional_payment_branches(payment)?;
    let [ir::CostPart::Life(Expr::Constant(life))] = cost.parts.as_slice() else {
        return None;
    };
    (u32::try_from(*life).is_ok()
        && *life > 0
        && matches!(payer, PlayerRef::FirstWilling(players)
            if matches!(players.as_ref(), PlayerSet::OthersThan(EventSubject)))
        && is_library_top(objects, &EventSubject)
        && buries_top(paid, &EventSubject, result)
        && draws_one(declined, &EventSubject))
    .then(|| crate::compiler_static_replacement::revealed_draw_denial(*life))
}

fn optional_draw_step(instructions: &[Instruction]) -> Option<Lowered> {
    use ObjectFilter::{AnyOf, CardType as IsType, HasKeyword, Subtype};
    use ir::Keyword::{Flying, Landwalk};

    let [
        Instruction::Effect {
            operation:
                Operation::ChooseAction {
                    actor: One(AbilityController),
                    options,
                    villainous: false,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let [ir::Operand::Program(skip), ir::Operand::Program(draw)] = options.as_slice() else {
        return None;
    };
    let Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Players(One(AbilityController)),
        changes,
        duration: ir::Duration::UntilNextTurn(AbilityController),
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = replacement_action(skip)?
    else {
        return None;
    };
    let [ir::Change::PlayerRule(ir::PlayerRule::AttackedOnlyBy(ObjectFilter::AllOf(parts)))] =
        changes.as_slice()
    else {
        return None;
    };
    let ([IsType(CardType::Creature), AnyOf(exceptions)]
    | [AnyOf(exceptions), IsType(CardType::Creature)]) = parts.as_slice()
    else {
        return None;
    };
    (matches!(exceptions.as_slice(),
        [HasKeyword(Flying), HasKeyword(Landwalk(filter))]
        | [HasKeyword(Landwalk(filter)), HasKeyword(Flying)]
        if matches!(filter.as_ref(), Subtype(SubType::Island)))
        && draws_one(draw, &AbilityController))
    .then(crate::compiler_skip_replacement::optional_draw_step_attack_restriction)
}

fn after_cancel(instructions: &[Instruction]) -> Option<&[Instruction]> {
    let [
        Instruction::Effect {
            operation:
                Operation::ModifyEvent {
                    change: EventChange::Cancel,
                },
            ..
        },
        rest @ ..,
    ] = instructions
    else {
        return None;
    };
    Some(rest)
}

fn replacement_action(program: &Program) -> Option<&Operation> {
    // Schema 230 may repeat the outer cancellation inside the selected branch.
    let [Instruction::Effect { operation, .. }] =
        after_cancel(&program.instructions).unwrap_or(&program.instructions)
    else {
        return None;
    };
    Some(operation)
}

fn is_library_top(objects: &ObjectSet, player: &PlayerRef) -> bool {
    let ObjectSet::Take {
        objects,
        count: Expr::Constant(1),
        from: ir::SequenceEnd::Top,
    } = objects
    else {
        return false;
    };
    matches!(
        objects.as_ref(),
        ObjectSet::Zone {
            scope: ir::ZoneScope::Players { players: One(owner), zone: ir::EventZone::Library },
            kind: ir::ObjectKind::Card,
            filter: ObjectFilter::Any,
        } if same_draw_player(owner, player)
    )
}

fn draws_one(program: &Program, player: &PlayerRef) -> bool {
    matches!(replacement_action(program),
        Some(Operation::Draw { players: One(drawer), amount: Expr::Constant(1) })
        if same_draw_player(drawer, player))
}

fn buries_top(program: &Program, player: &PlayerRef, reveal: &ir::ResultId) -> bool {
    matches!(replacement_action(program),
        Some(Operation::Move {
            objects, destination: ir::MovementDestination::OwnersGraveyard(arrival), qualifiers,
        }) if arrival.counters.is_empty() && arrival.states.is_empty() && qualifiers.is_empty()
            && (is_library_top(objects, player)
                || matches!(objects, ObjectSet::Observed(result) if result.0 == reveal.0)))
}

fn same_draw_player(actual: &PlayerRef, expected: &PlayerRef) -> bool {
    matches!(
        (actual, expected),
        (AbilityController, AbilityController) | (EventSubject, EventSubject)
    )
}
