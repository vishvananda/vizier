//! Bind paid Prowl effects to their original spell or entering permanent.

use oracle_ir_grammar::model::ir;

use crate::{AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, TargetSpecPredicate};

use super::{
    Lowered, Source, single_announced_target, single_operation, spell_program, tokens, unannounced,
};

pub(super) fn paid(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::CostPaid(ir::CastCost::Prowl)),
        }
    )
}

pub(super) fn spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let (
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
        prefix,
    ) = body.instructions.split_last()?
    else {
        return None;
    };
    if prefix.is_empty() || !paid(condition) || !otherwise.instructions.is_empty() {
        return None;
    }
    let operation = single_operation(then)?;
    let lowered = match operation {
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(amount),
        } => crate::compiler_draw::controller_draw_spell(spell_program::bounded_count(*amount)?),
        operation => spell_program::unannounced_spell(operation)?,
    };
    let (AbilityAst::SpellEffects(mut bonus), _, _) = lowered else {
        return None;
    };
    if !bonus.targets.is_empty()
        || !matches!(
            bonus.effects.as_slice(),
            [EffectSpec::GrantExtraTurn
                | EffectSpec::Primitive(EffectPrimitive::Draw {
                    recipient: EffectRecipient::AbilityController,
                    ..
                })]
        )
    {
        return None;
    }
    let primary = damage_tokens(announcement, prefix, source).or_else(|| {
        spell_program::lower(
            announcement,
            &ir::Program {
                instructions: prefix.to_vec(),
            },
            reminder,
            source,
        )
    })?;
    crate::compiler_prowl_riders::append(primary, bonus.effects.pop()?)
}

pub(super) fn entry(
    announcement: &ir::Announcement,
    body: &ir::Program,
    reminder: bool,
    source: Source<'_>,
) -> Option<Lowered> {
    let (AbilityAst::SpellEffects(spell), _, _) = library_exile(announcement, body)
        .or_else(|| spell_program::lower(announcement, body, reminder, source))?
    else {
        return None;
    };
    let (mut ast, syntax, _) = crate::compiler_triggers::enter_draw::entry_draw(1);
    let AbilityAst::TriggeredEffects {
        trigger,
        targets,
        effects,
        ..
    } = &mut ast
    else {
        return None;
    };
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::SourceProwlPaid);
    *targets = spell.targets;
    *effects = spell.effects;
    Some((ast, syntax, "trigger.prowl_paid_entry"))
}

fn damage_tokens(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{DamageEvent, ObjectFilter, ObjectKind, PlayerRef::AbilityController, PlayerSet};
    if !unannounced(announcement) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateTokens {
                    players: PlayerSet::One(AbilityController),
                    tokens,
                    entry,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let [
        ir::TokenSpec {
            amount:
                ir::Expr::EventHistory {
                    event,
                    window: ir::HistoryWindow::ThisTurn,
                    measure: ir::HistoryMeasure::TotalAmount,
                },
            words: ir::TokenWords::CreatingEffect,
            recipe: ir::TokenRecipe::Defined(definition),
        },
    ] = tokens.as_slice()
    else {
        return None;
    };
    if entry.controller.is_some()
        || entry.tapped
        || !entry.counters.is_empty()
        || !entry.states.is_empty()
        || !matches!(
            event.as_ref(),
            ir::EventSpec::Damage(DamageEvent {
                source_kind: ObjectKind::Any,
                sources: ObjectFilter::Any,
                recipients: ir::DamageRecipients::Players(PlayerSet::OpponentsOf(
                    AbilityController
                )),
                kind: ir::DamageKind::Any,
                grouping: ir::DamageGrouping::SourceRecipient,
                subject: ir::DamageSubject::Recipient,
            })
        )
    {
        return None;
    }
    Some(crate::compiler_prowl_effects::damage_count_tokens(
        tokens::creature(definition, source.clause)?,
    ))
}

fn library_exile(announcement: &ir::Announcement, body: &ir::Program) -> Option<Lowered> {
    use ir::{
        Instruction::Effect, ObjectFilter, Operation, PlayerRef, PlayerRef::AbilityController,
        PlayerSet,
    };
    let target = single_announced_target(announcement)?;
    if !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.filter, ObjectFilter::Any)
        || !matches!(
            target.players,
            Some(PlayerSet::OpponentsOf(AbilityController))
        )
    {
        return None;
    }
    let [
        Effect {
            operation:
                Operation::Search {
                    searcher: AbilityController,
                    library_owner:
                        PlayerRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        },
                    top: None,
                    choices,
                    also,
                    either: false,
                    outside: false,
                },
            result,
        },
        Effect {
            operation:
                Operation::Move {
                    objects: ir::ObjectSet::Selected(selected),
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            arrival,
                        },
                    qualifiers,
                },
            ..
        },
        Effect {
            operation:
                Operation::Shuffle {
                    players:
                        PlayerSet::One(PlayerRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        }),
                    excluding: None,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::SearchChoice {
            count: ir::Count::AsManyAsCan(ir::Expr::Constant(count)),
            filter: ObjectFilter::Any,
            constraints,
        },
    ] = choices.as_slice()
    else {
        return None;
    };
    if selected.0 != result.0
        || !also.is_empty()
        || !constraints.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    let count = u16::try_from(*count).ok().filter(|count| *count > 0)?;
    Some(crate::compiler_prowl_effects::exile_from_library(
        TargetSpecPredicate::OpponentPlayer,
        count,
    ))
}
