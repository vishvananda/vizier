//! Consumers of the source spell's actual casting payment colors.

use oracle_ir_grammar::model::ir;

use crate::{
    CounterChangeAmount, EffectDuration, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr,
    ResolutionNumberExpression, TargetSpecPredicate,
    ability_spec::{one, spell_effects, static_effect_ast},
    compiler_converge::bind_first_effect,
    compiler_draw_life::{DrawLifeCount, bound_spell},
};

use super::{
    Lowered, creature_permanent, first_target, is_source_entry, permanents,
    single_announced_target, single_operation, single_target, spell_program, tokens, unannounced,
};
use ir::{
    Ability, Expr::Constant, Instruction, ObjectRef::Source, Operation,
    PlayerRef::AbilityController, PlayerSet::One,
};

pub(super) fn lower(ability: &Ability, clause: Option<&str>) -> Option<Lowered> {
    let (ability, labelled) = match ability {
        Ability::WithPresentation { ability, label, .. } => match label.as_deref() {
            Some("Converge") => (ability.as_ref(), true),
            None => (ability.as_ref(), false),
            _ => return None,
        },
        ability => (ability, false),
    };
    match ability {
        Ability::Replacement {
            active: ir::ReplacementActive::SourceEntering,
            event:
                ir::ReplacementEvent::Enter {
                    objects: ir::ObjectFilter::SameObject(Source),
                },
            body,
        } => {
            let (counter, amount) = permanents::entry_counter_operands(body)?;
            if !distinct_cast_colors(amount) {
                return None;
            }
            bind_first_effect(
                static_effect_ast(EffectSpec::EntersWithCounters {
                    counter,
                    count: crate::EntryCounterAmount::Expression(NumberExpr::Constant(1)),
                }),
                if labelled {
                    "converge.entry_counters"
                } else {
                    "mana.colors_spent.entry_counters"
                },
            )
        }
        Ability::Spell { announcement, body } => spell(announcement, body, labelled, clause),
        Ability::Triggered {
            event,
            intervening_if: None,
            limits:
                ir::TriggerLimits {
                    per_turn: None,
                    total: None,
                },
            announcement,
            body,
        } if is_source_entry(event) && unannounced(announcement) => entry_draw(body, labelled),
        _ => None,
    }
}

pub(super) fn distinct_cast_colors(amount: &ir::Expr) -> bool {
    matches!(
        amount,
        ir::Expr::ManaSpent {
            object: Source,
            filter: ir::SpentManaFilter {
                colors: None,
                snow: false
            },
            aggregation: ir::SpentManaAggregation::DistinctColors,
        }
    )
}

fn spell(
    announcement: &ir::Announcement,
    body: &ir::Program,
    labelled: bool,
    clause: Option<&str>,
) -> Option<Lowered> {
    if unannounced(announcement) && spell_program::mana_colors_bound_draw(body) {
        let (ast, syntax, mechanic) = bound_spell(DrawLifeCount::ManaColorsSpent);
        return Some((
            ast,
            syntax,
            if labelled {
                "card_flow.bound_converge_draw_life"
            } else {
                mechanic
            },
        ));
    }
    let [Instruction::Effect { operation, .. }, rest @ ..] = body.instructions.as_slice() else {
        return None;
    };
    let (ast, named, unnamed) = if unannounced(announcement) {
        match operation {
            Operation::Draw {
                players: One(AbilityController),
                amount,
            } if distinct_cast_colors(amount) => {
                let (draw, named, unnamed) = match rest {
                    [] => (
                        EffectPrimitive::Draw {
                            count: NumberExpr::Constant(1),
                            recipient: EffectRecipient::AbilityController,
                        },
                        "converge.draw",
                        "mana.colors_spent.draw",
                    ),
                    [Instruction::Effect { operation, .. }] => (
                        EffectPrimitive::DrawThenDiscardChosen {
                            draw_count: 1,
                            discard_count: discard_count(operation)?,
                            recipient: EffectRecipient::AbilityController,
                            only_if_drawn: false,
                            optional: false,
                        },
                        "converge.draw_discard",
                        "mana.colors_spent.draw_discard",
                    ),
                    _ => return None,
                };
                (
                    spell_effects(Vec::new(), vec![EffectSpec::Primitive(draw)], None),
                    named,
                    unnamed,
                )
            }
            Operation::DealDamage {
                source: Source,
                preventable: true,
                recipients,
                amount,
                rider: None,
                additional: additional_damage,
            } if additional_damage.is_empty()
                && distinct_cast_colors(amount)
                && rest.is_empty() =>
            {
                (
                    spell_program::creature_mass_damage(recipients, 1)?.0,
                    "converge.damage",
                    "mana.colors_spent.damage",
                )
            }
            Operation::CreateTokens {
                players: One(AbilityController),
                tokens: recipes,
                entry,
            } if rest.is_empty()
                && entry.controller.is_none()
                && !entry.tapped
                && entry.counters.is_empty()
                && entry.states.is_empty() =>
            {
                let [
                    ir::TokenSpec {
                        amount,
                        words: ir::TokenWords::CreatingEffect,
                        recipe: ir::TokenRecipe::Defined(token),
                    },
                ] = recipes.as_slice()
                else {
                    return None;
                };
                if !distinct_cast_colors(amount) {
                    return None;
                }
                (
                    spell_effects(
                        Vec::new(),
                        vec![EffectSpec::CreateToken {
                            count: ResolutionNumberExpression::Constant(1),
                            token: tokens::creature(token, clause)?,
                        }],
                        None,
                    ),
                    "converge.tokens",
                    "mana.colors_spent.tokens",
                )
            }
            _ => return None,
        }
    } else {
        match operation {
            Operation::Discard {
                players,
                amount,
                random: false,
            } if rest.is_empty()
                && spell_program::first_player(players)
                && distinct_cast_colors(amount)
                && spell_program::plain_player(single_announced_target(announcement)?) =>
            {
                (
                    spell_effects(
                        vec![one(TargetSpecPredicate::Player)],
                        vec![EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
                            count: NumberExpr::Constant(1),
                            player: EffectRecipient::Target,
                            chooser: EffectRecipient::Target,
                        })],
                        None,
                    ),
                    "converge.discard",
                    "mana.colors_spent.discard",
                )
            }
            Operation::PutCounters { placements }
                if creature_permanent(single_target(announcement)?) =>
            {
                (
                    target_counters(placements, rest)?,
                    "converge.counters",
                    "mana.colors_spent.counters",
                )
            }
            _ => return None,
        }
    };
    bind_first_effect(ast, if labelled { named } else { unnamed })
}

fn target_counters(
    placements: &[ir::CounterPlacement],
    rest: &[Instruction],
) -> Option<crate::AbilityAst> {
    let [
        ir::CounterPlacement {
            kind,
            amount,
            recipients: ir::Recipients::Objects(objects),
            selection: None,
        },
    ] = placements
    else {
        return None;
    };
    if !distinct_cast_colors(amount) || !first_target(objects) {
        return None;
    }
    let mut effects = vec![EffectSpec::Primitive(
        EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(permanents::counter(kind)?),
            amount: CounterChangeAmount::Fixed(1),
            recipient: EffectRecipient::Target,
        },
    )];
    let duration = match rest {
        [] => None,
        [
            Instruction::Effect {
                operation:
                    Operation::CreateContinuousEffect {
                        source: Source,
                        affected: ir::EffectSubjects::Objects(objects),
                        changes,
                        duration: ir::Duration::EndOfTurn,
                        evaluation: ir::EffectEvaluation::Snapshot,
                    },
                ..
            },
        ] if first_target(objects) => {
            let [ir::Change::GrantKeyword(keyword)] = changes.as_slice() else {
                return None;
            };
            effects.push(EffectSpec::GrantKeyword {
                keyword: super::super::keywords::granted_flag(keyword)?,
                recipient: EffectRecipient::Target,
            });
            Some(EffectDuration::UntilEndOfTurn)
        }
        _ => return None,
    };
    Some(spell_effects(
        vec![one(super::creature_target())],
        effects,
        duration,
    ))
}

fn discard_count(operation: &Operation) -> Option<u16> {
    let Operation::Discard {
        players: One(AbilityController),
        amount: Constant(count),
        random: false,
    } = operation
    else {
        return None;
    };
    spell_program::bounded_count(*count)
}

fn entry_draw(body: &ir::Program, labelled: bool) -> Option<Lowered> {
    let [
        Instruction::Optional {
            decider: AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::Draw {
                    players: One(AbilityController),
                    amount,
                },
            result,
        },
        Instruction::If {
            condition:
                ir::Condition::Compare {
                    left: ir::Expr::Performed(drawn),
                    test:
                        ir::NumberTest::Compare {
                            comparison: ir::Comparison::Greater,
                            value: Constant(0),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !distinct_cast_colors(amount) || drawn.0 != result.0 || !otherwise.instructions.is_empty() {
        return None;
    }
    Some(crate::compiler_converge_entry_draw::entry_draw(
        discard_count(single_operation(then)?)?,
        labelled,
    ))
}
