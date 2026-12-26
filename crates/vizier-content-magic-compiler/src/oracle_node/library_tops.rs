//! The current top card of each player's library, or of each opponent's.
//! Work: one card for each player and one predicate pass over those.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
    objects::Objects,
    players, receipt,
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_PLAYERS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, ObjectPredicate, Operation,
    Register, SelectorKind, ValueType,
};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
    players: &ir::PlayerSet,
) -> Lowered<Objects> {
    let opponents = matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    );
    let targeted = matches!(players, ir::PlayerSet::Targets(_));
    if !opponents && !targeted && !matches!(players, ir::PlayerSet::All) {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("library tops of all players here"),
        ));
    }
    let players = if targeted {
        targeted_players(lowering, scope, set, players)?
    } else {
        players::turn_order(scope)
    };
    let depth = i64::from(scope.library_depth.unwrap_or(1));
    let depth = scope.emitter.constant(depth);
    let tops = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: tops,
        selector: SelectorKind::TopLibraryCardsOfPlayers,
        inputs: vec![players, depth],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    if opponents {
        // The cards of the libraries that an opponent owns.
        let you = scope.controller();
        let theirs = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.push(Operation::SelectMatching {
            out: theirs,
            objects: tops,
            predicate: ObjectPredicate::OwnedByOpponentOf(0),
            inputs: vec![you],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        return Ok(Objects::Set(theirs, MAXIMUM_BOUNDED_ITEMS));
    }
    Ok(Objects::Set(tops, MAXIMUM_BOUNDED_ITEMS))
}

/// The players of a group of targets that are still legal (rule 608.2b), in
/// turn order. Work: one visit of each player for each target.
fn targeted_players(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
    players: &ir::PlayerSet,
) -> Lowered<Register> {
    let visited = players::visited_players(lowering, scope, players)?;
    let Some(tag) = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value: item,
        });
    });
    Ok(receipt::load(scope, tag, ValueType::PlayerSet))
}

/// Keep the observation tied to the reveal that produced it. Neither a
/// second query of the libraries nor a count of the subsequent draws
/// represents the set that players actually revealed.
pub(super) fn counted_reveal(
    lowering: &mut Lowering,
    resolution: super::bindings::Resolution,
    program: &ir::Program,
) -> Option<Lowered<super::frame::NodeBody>> {
    use super::{bindings::Resolution, frame::NodeBody};
    use crate::compiler_parley::{self, RevealReward};
    use ir::{
        Expr,
        Instruction::Effect,
        ObjectSet, Operation,
        PlayerRef::AbilityController,
        PlayerSet::{All, One},
    };
    use vizier_rules::ProgramKind;
    let [
        Effect {
            operation:
                Operation::Reveal {
                    objects: ObjectSet::LibraryTops(All),
                },
            result,
        },
        rewards @ ..,
        Effect {
            operation:
                Operation::Draw {
                    players: All,
                    amount: Expr::Constant(1),
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    if result.0 == u32::MAX {
        return None;
    }
    let kind = match resolution {
        Resolution::Triggered => ProgramKind::TriggerResolution,
        Resolution::Spell | Resolution::Activated => ProgramKind::Resolution,
        Resolution::Other => return None,
    };
    let reward = if let [
        Effect {
            operation:
                Operation::CreateTokens {
                    players: One(AbilityController),
                    tokens,
                    entry,
                },
            ..
        },
    ] = rewards
    {
        let [token] = tokens.as_slice() else {
            return None;
        };
        if entry.tapped
            || entry.controller.is_some()
            || !entry.counters.is_empty()
            || !entry.states.is_empty()
            || !counted_nonlands(&token.amount, result)
        {
            return None;
        }
        let definition = match super::tokens::recipe(lowering, &token.words, &token.recipe) {
            Ok(token) => token,
            Err(error) => return Some(Err(error)),
        };
        RevealReward::Token(Box::new(definition))
    } else if let [
        Effect {
            operation:
                Operation::AddMana {
                    players: One(AbilityController),
                    mana:
                        ir::ManaProduction::Repeat {
                            production,
                            amount,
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
                    amount: life,
                },
            ..
        },
    ] = rewards
        && let ir::ManaProduction::Amount {
            color,
            amount: Expr::Constant(1),
        } = production.as_ref()
        && counted_nonlands(amount, result)
        && counted_nonlands(life, result)
    {
        RevealReward::ManaAndLife {
            color: super::vocabulary::fixed_color(color)?,
            life: 1,
        }
    } else {
        return None;
    };
    let mut body = NodeBody::from_program(compiler_parley::program(kind, &reward));
    if let RevealReward::Token(token) = reward {
        body.tokens.push(*token);
    }
    Some(Ok(body))
}

fn counted_nonlands(amount: &ir::Expr, revealed: &ir::ResultId) -> bool {
    use ir::{ObjectFilter as Filter, ObjectSet};
    use oracle_ir_grammar::model::mtg_types::CardType;
    matches!(amount, ir::Expr::CountObjects(set)
        if matches!(set.as_ref(),ObjectSet::Matching {objects,filter:Filter::Not(excluded)}
            if matches!(objects.as_ref(),ObjectSet::Observed(id) if id.0==revealed.0)
            && matches!(excluded.as_ref(),Filter::CardType(CardType::Land))))
}
