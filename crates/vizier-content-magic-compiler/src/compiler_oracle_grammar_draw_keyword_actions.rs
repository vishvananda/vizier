//! Keyword procedures composed with a draw, preserving order and result bindings.

use crate::ability_spec::{one, spell_effects};
use crate::{EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::super::{
    cast_observers, payment, single_announced_target, single_operation, target_domain, unannounced,
};
use super::{Lowered, Source, draw, draw_count};

use ir::PlayerRef::AbilityController;
use ir::{Expr, Instruction, ObjectRef, ObjectSet, Operation, PlayerSet};

pub(super) fn lower(
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return airbend_draw(announcement, body);
    }
    pair(body)
        .or_else(|| crate::compiler_time_travel::spell(time_travel_count(single_operation(body)?)?))
        .or_else(|| clash(body))
        .or_else(|| waterbend(body))
        .or_else(|| cast_origin_draw(single_operation(body)?, source))
}

fn pair(body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::Effect {
            operation: first, ..
        },
        Instruction::Effect {
            operation: second, ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if draw_count(second)? != 1 {
        return None;
    }
    let times = time_travel_count(first)?;
    Some((
        spell_effects(
            Vec::new(),
            vec![EffectSpec::TimeTravel { times }, draw(1)],
            None,
        ),
        "spell.time_travel",
        "counter.time_travel",
    ))
}

fn time_travel_count(operation: &Operation) -> Option<u16> {
    let Operation::Keyword {
        actor: PlayerSet::One(AbilityController),
        action: ir::KeywordAction::TimeTravel { times },
    } = operation
    else {
        return None;
    };
    match times {
        None => Some(1),
        Some(Expr::Constant(times)) => u16::try_from(*times)
            .ok()
            .filter(|times| *times > 0 && *times <= u16::MAX / 4),
        Some(_) => None,
    }
}

fn airbend_draw(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    let [
        Instruction::Effect {
            operation:
                Operation::Keyword {
                    actor: PlayerSet::One(AbilityController),
                    action:
                        ir::KeywordAction::Airbend {
                            object:
                                ObjectRef::Target {
                                    slot: ir::TargetSlot(0),
                                    index: 0,
                                },
                        },
                },
            ..
        },
        Instruction::Effect { operation, .. },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let target = single_announced_target(announcement)?;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !matches!(&target.filter, ir::ObjectFilter::Not(filter) if matches!(filter.as_ref(), ir::ObjectFilter::CardType(CardType::Land)))
    {
        return None;
    }
    Some((
        spell_effects(
            vec![one(super::super::super::target_move::destruction_filter(
                &target.filter,
            )?)],
            vec![
                EffectSpec::Airbend { optional: false },
                draw(draw_count(operation)?),
            ],
            None,
        ),
        "spell.airbend",
        "airbend",
    ))
}

fn clash_win(operation: &Operation) -> Option<&ir::Program> {
    let Operation::Clash {
        actor: PlayerSet::One(AbilityController),
        opponents: PlayerSet::OpponentsOf(AbilityController),
        won,
        lost,
    } = operation
    else {
        return None;
    };
    let ([won], [lost]) = (won.as_slice(), lost.as_slice()) else {
        return None;
    };
    lost.instructions.is_empty().then_some(won)
}

pub(in crate::compiler::oracle_grammar::lowering) fn entry_clash(
    event: &ir::EventSpec,
    operation: &Operation,
) -> Option<Lowered> {
    use super::super::super::{counters, is_source_entry};
    if !is_source_entry(event) {
        return None;
    }
    let (ObjectSet::One(ObjectRef::Source), counter, count) =
        counters::placement(single_operation(clash_win(operation)?)?)?
    else {
        return None;
    };
    (count > 0).then_some(())?;
    Some((
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            EffectSpec::Clash {
                success: vec![counters::source_change(counter, count)],
                repeat_process: false,
            },
        ),
        "clash",
        "clash",
    ))
}

fn clash(body: &ir::Program) -> Option<Lowered> {
    let (repeat, instructions) = match body.instructions.as_slice() {
        [Instruction::Repeatable(program)] => (true, program.instructions.as_slice()),
        instructions => (false, instructions),
    };
    let (Instruction::Effect { operation, .. }, prefix) = instructions.split_last()? else {
        return None;
    };
    let won = clash_win(operation)?;
    let mut effects = match prefix {
        [] if !repeat => Vec::new(),
        [
            Instruction::Effect {
                operation: cards, ..
            },
        ] => vec![draw(draw_count(cards)?)],
        [
            Instruction::Effect {
                operation:
                    Operation::LoseLife {
                        players: PlayerSet::One(AbilityController),
                        amount: Expr::Constant(life_loss),
                    },
                ..
            },
            Instruction::Effect {
                operation: cards, ..
            },
        ] if *life_loss > 0 => vec![
            EffectSpec::LoseLife {
                amount: NumberExpr::Constant(*life_loss),
                recipient: EffectRecipient::AbilityController,
            },
            draw(draw_count(cards)?),
        ],
        _ => return None,
    };
    let success = match (repeat, single_operation(won)) {
        (true, Some(Operation::RepeatProcess)) => Vec::new(),
        (false, None) if won.instructions.is_empty() => Vec::new(),
        (
            false,
            Some(Operation::Move {
                objects: ObjectSet::One(ObjectRef::Source),
                destination: ir::MovementDestination::OwnersHand(arrival),
                qualifiers,
            }),
        ) if arrival.counters.is_empty() && arrival.states.is_empty() && qualifiers.is_empty() => {
            vec![EffectSpec::Primitive(EffectPrimitive::MoveSource(
                crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: crate::ZoneMoveDestination::OwnerHand,
                },
            ))]
        }
        _ => return None,
    };
    effects.push(EffectSpec::Clash {
        success,
        repeat_process: repeat,
    });
    Some((spell_effects(Vec::new(), effects, None), "clash", "clash"))
}

fn waterbend(body: &ir::Program) -> Option<Lowered> {
    let (Instruction::Effect { operation, .. }, remainder) = body.instructions.split_first()?
    else {
        return None;
    };
    let cards = draw_count(operation)?;
    let (AbilityController, cost, crate::ResolutionPaymentOutcome::Declined, branch) =
        payment::optional_payment(remainder)?
    else {
        return None;
    };
    let [ir::CostPart::Waterbend(mana)] = cost.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(cost)] = mana.as_slice() else {
        return None;
    };
    let Operation::Discard {
        players: PlayerSet::One(AbilityController),
        amount: Expr::Constant(count),
        random: false,
    } = single_operation(branch)?
    else {
        return None;
    };
    Some((
        spell_effects(
            Vec::new(),
            vec![
                draw(cards),
                EffectSpec::DiscardUnlessWaterbend {
                    cost: (*cost),
                    count: super::bounded_count(*count)?,
                },
            ],
            None,
        ),
        "spell.discard_unless_waterbend",
        "card_flow.discard_unless_waterbend",
    ))
}

fn cast_origin_draw(operation: &Operation, source: Source<'_>) -> Option<Lowered> {
    let Operation::Draw {
        players: PlayerSet::One(AbilityController),
        amount:
            Expr::EventHistory {
                event,
                window: ir::HistoryWindow::ThisTurn,
                measure: ir::HistoryMeasure::Occurrences,
            },
    } = operation
    else {
        return None;
    };
    cast_observers::outside_controller_hand(event).then_some(())?;
    Some((
        spell_effects(
            Vec::new(),
            vec![EffectSpec::Primitive(EffectPrimitive::Draw {
                count: vizier_content_magic::paradox_program::count(),
                recipient: EffectRecipient::AbilityController,
            })],
            None,
        ),
        "spell.cast_origin_draw",
        if cast_observers::labelled_paradox(source.clause) {
            "paradox.draw"
        } else {
            "cast_origin.draw"
        },
    ))
}
