//! Copies entering against the players of one visit (508.4, 608.2f).
//! Gather only the defenders. The invariant source, count and definition
//! belong to a single proposal with one result after replacements.

use super::{Lowered, Lowering, NodeCapability, Resolution, Scope, objects, players};
use crate::oracle_node::receipt;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, GATHERED_PLAYERS_CAPTURE, Operation, ProposalKind, ValueType};

pub(in crate::oracle_node) fn by_defender(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    tokens,
                    entry,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [token] = tokens.as_slice() else {
        return None;
    };
    let [
        ir::BattlefieldState::Attacking {
            player: Some(ir::PlayerRef::Bound(player)),
            or_planeswalker: false,
        },
    ] = entry.states.as_slice()
    else {
        return None;
    };
    if player.0 != binding
        || entry.controller.is_some()
        || !entry.counters.is_empty()
        || !matches!(token.words, ir::TokenWords::CreatingEffect)
        || !matches!(token.amount, ir::Expr::Constant(_))
        || scope.loop_player.is_some()
        || scope.resolution != Resolution::Triggered
        || !scope.emitter.at_root()
    {
        return None;
    }
    let (source, exceptions, own) = if let ir::TokenRecipe::Copy { object, exceptions } =
        &token.recipe
        && (objects::is_source(scope, object) || matches!(object, ir::ObjectRef::EventSubject))
    {
        let own = objects::is_source(scope, object);
        let copied = super::copied_object(lowering, scope, object)
            .map(|copied| super::copied_register(scope, copied));
        (copied, exceptions, own)
    } else if let ir::TokenRecipe::CopyEach {
        objects,
        exceptions,
    } = &token.recipe
        && objects::cards_exiled_with_source(objects)
    {
        (
            super::set_of(lowering, scope, objects).map(|set| set.0),
            exceptions,
            false,
        )
    } else {
        return None;
    };
    Some(source.and_then(|source| {
        let mut spec = crate::compiler_token_copy::creature_copy_token();
        if own {
            if lowering.source_creature {
                spec.self_reference_is_creature = true;
            } else {
                spec.permanent_types = vec![crate::PermanentType::Artifact];
            }
        }
        let links = super::apply_exceptions(lowering, &mut spec, exceptions)?;
        super::insert_links(lowering, token, &spec, links)?;
        let count = lowering.field("amount", |lowering| {
            super::super::count(lowering, scope, &token.amount)
        })?;
        let definition = scope.emitter.parameter(ValueType::Definition);
        let controller = scope.controller();
        let tag = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
            .ok_or_else(|| {
                lowering.refuse(
                    "PlayerSet",
                    domain,
                    NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
                )
            })?;
        let visited = lowering.field("players", |lowering| {
            players::visited_players(lowering, scope, domain)
        })?;
        players::each_player(
            scope,
            visited,
            players::Timing::TurnOrder,
            |scope, value| {
                scope.emitter.push(Operation::Capture {
                    capture_tag: tag,
                    value,
                });
            },
        );
        let defenders = receipt::load(scope, tag, ValueType::PlayerSet);
        let tapped = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: tapped,
            value: entry.tapped,
        });
        let inputs = vec![source, definition, controller, count, tapped, defenders];
        let outer = scope.result.replace(result.0);
        super::super::created::record(scope, &inputs);
        scope.result = outer;
        scope.tokens.push(spec);
        scope.emitter.require(Capability::CreateTokenProposal);
        scope.emitter.push(Operation::ProposeEvent {
            kind: ProposalKind::CreateTokenCopy,
            inputs,
        });
        Ok(())
    }))
}

#[cfg(test)]
#[path = "copy_defenders_tests.rs"]
mod tests;
