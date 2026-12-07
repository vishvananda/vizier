//! Rewards tied to the nonland cards observed by one shared reveal.
use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::compiler_parley::{self, RevealReward};

use super::{Lowered, Source, activation, color, tokens, unannounced};
use ir::{
    Expr,
    Instruction::Effect,
    ObjectFilter as Filter, ObjectRef, ObjectSet, Operation,
    PlayerRef::AbilityController,
    PlayerSet::{All, One},
};

pub(super) fn source_attack(
    event: &ir::EventSpec,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !matches!(
        event,
        ir::EventSpec::Object {
            event: ir::ObjectEvent::Attacks,
            objects: Filter::SameObject(ObjectRef::Source),
        }
    ) {
        return None;
    }
    let (revealed, middle) = reveal_and_draw(body)?;
    let [Effect { operation, .. }] = middle else {
        return None;
    };
    let (token, false) = tokens::token_batch(operation)? else {
        return None;
    };
    let ir::TokenSpec {
        recipe: ir::TokenRecipe::Defined(definition),
        amount,
        words,
    } = token
    else {
        return None;
    };
    if !counted_nonlands(amount, revealed) {
        return None;
    }
    let token = match words {
        ir::TokenWords::CreatingEffect => tokens::creature(definition, source.clause)?,
        ir::TokenWords::Rules => tokens::predefined(definition)?.0,
    };
    Some(compiler_parley::source_attack(
        RevealReward::Token(Box::new(token)),
        labelled(source),
    ))
}

pub(super) fn activated(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
    source: Source<'_>,
) -> Option<Lowered> {
    if !unannounced(announcement) {
        return None;
    }
    let (revealed, middle) = reveal_and_draw(body)?;
    let [
        Effect {
            operation:
                Operation::AddMana {
                    players: One(AbilityController),
                    mana:
                        ir::ManaProduction::Repeat {
                            production,
                            amount: mana_count,
                            choice: ir::ManaChoiceTiming::Once,
                        },
                    restriction: None,
                },
            ..
        },
        Effect {
            operation:
                Operation::GainLife {
                    players: One(AbilityController),
                    amount: life_count,
                },
            ..
        },
    ] = middle
    else {
        return None;
    };
    let ir::ManaProduction::Amount {
        color: mana_color,
        amount: Expr::Constant(1),
    } = production.as_ref()
    else {
        return None;
    };
    if !counted_nonlands(mana_count, revealed) || !counted_nonlands(life_count, revealed) {
        return None;
    }
    Some(compiler_parley::activated_reward(
        activation::fixed_activation(cost, limits)?,
        RevealReward::ManaAndLife {
            color: color(mana_color)?,
            life: 1,
        },
        labelled(source),
    ))
}

fn reveal_and_draw(body: &ir::Program) -> Option<(&ir::ResultId, &[ir::Instruction])> {
    let [
        Effect {
            operation:
                Operation::Reveal {
                    objects: ObjectSet::LibraryTops(All),
                },
            result,
        },
        middle @ ..,
        Effect {
            operation:
                Operation::Draw {
                    players: All,
                    amount: Expr::Constant(1),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    Some((result, middle))
}

fn counted_nonlands(amount: &Expr, revealed: &ir::ResultId) -> bool {
    let Expr::CountObjects(counted) = amount else {
        return false;
    };
    matches!(counted.as_ref(), ObjectSet::Matching { objects, filter: Filter::Not(excluded) }
        if matches!(excluded.as_ref(), Filter::CardType(CardType::Land))
            && matches!(objects.as_ref(), ObjectSet::Observed(id) if id.0 == revealed.0))
}

fn labelled(source: Source<'_>) -> bool {
    source
        .clause
        .is_some_and(|clause| clause.starts_with("Parley — "))
}
