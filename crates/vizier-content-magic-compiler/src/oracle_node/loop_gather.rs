//! The steps of a loop over players that a player's own number or choice sets,
//! each as one action of all players: a change of life, a discard or a
//! sacrifice of their own number, and a counter on what they choose. Rules 101.4 and 608.2e: the first
//! action is performed for all players at the same time, then the next one.
//! A choice is made in turn order, and what all players chose is taken by one
//! action after the last choice.
//!
//! Work: one visit of each player for each step, and one pass over the
//! gathered set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    GATHERED_DISCARDS_CAPTURE, GATHERED_OBJECTS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation,
    Register, ValueType,
};

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment::{self, Taken};
use super::operation::each_player_places;
use super::players::{self, Visited};
use super::{receipt, values};

/// `None` is another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if scope.loop_player.is_some() || super::each_player_choice::choosing_players(domain).is_none()
    {
        return None;
    }
    let mut steps = Vec::with_capacity(body.instructions.len());
    for instruction in &body.instructions {
        steps.push(Step::of(binding, instruction)?);
    }
    // Changes of life totals alone have their own owner.
    if steps.iter().all(|step| matches!(step, Step::Life(_))) {
        return None;
    }
    Some(
        steps
            .into_iter()
            .try_for_each(|step| step.lower(lowering, scope, (instruction, domain), binding)),
    )
}

/// One instruction about the player's own things. Its numbers are read when
/// the step is performed (rule 608.2h).
enum Step<'a> {
    Life(&'a ir::Instruction),
    Discard(&'a ir::Expr),
    Sacrifice(&'a ir::PlayerRef, &'a ir::ObjectFilter, &'a ir::Expr),
    /// Chooses a permanent and puts counters on it.
    Counter(&'a ir::CounterPlacement, &'a ir::SelectionChoice),
}

impl<'a> Step<'a> {
    fn of(binding: u32, instruction: &'a ir::Instruction) -> Option<Self> {
        let own = |players: &ir::PlayerSet| matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding);
        let ir::Instruction::Effect { operation, .. } = instruction else {
            return None;
        };
        if let ir::Operation::LoseLife { players, .. } | ir::Operation::GainLife { players, .. } =
            operation
        {
            return own(players).then_some(Self::Life(instruction));
        }
        // The number is one for all players: it cannot name the visited one.
        if let ir::Operation::PutCounters { placements } = operation {
            let [placement] = placements.as_slice() else {
                return None;
            };
            let selection = placement.selection.as_ref()?;
            return matches!(&selection.player, ir::PlayerRef::Bound(player) if player.0 == binding)
                .then_some(Self::Counter(placement, selection));
        }
        if let ir::Operation::Discard {
            players,
            amount,
            random: false,
        } = operation
        {
            return own(players).then_some(Self::Discard(amount));
        }
        let ir::Operation::Sacrifice {
            players: players @ ir::PlayerSet::One(player),
            objects:
                ir::ObjectSet::Zone {
                    scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                    kind: ir::ObjectKind::Permanent,
                    filter,
                },
            choose: Some(ir::Count::AsManyAsCan(count) | ir::Count::Exactly(count)),
        } = operation
        else {
            return None;
        };
        own(players).then_some(Self::Sacrifice(player, filter, count))
    }

    /// One event of all players (rules 101.4 and 608.2e).
    fn lower(
        self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        (instruction, domain): (&ir::Instruction, &ir::PlayerSet),
        binding: u32,
    ) -> Lowered<()> {
        // No step removes a player, so each one visits the same players.
        let visited = visit(lowering, scope, domain)?;
        match self {
            Self::Life(step) => life_step(lowering, scope, visited, binding, step),
            Self::Counter(placement, selection) => {
                each_player_places(lowering, scope, visited, binding, placement, selection)
            }
            Self::Discard(amount) => {
                let set = set(lowering, scope, instruction, GATHERED_DISCARDS_CAPTURE)?;
                each(scope, visited, binding, |scope, item| {
                    let count = number(lowering, scope, amount)?;
                    accepted_payment::counted_discard(lowering, scope, item, (count, set))
                })?;
                take(scope, None, Some(set));
                Ok(())
            }
            Self::Sacrifice(player, filter, amount) => {
                let set = set(lowering, scope, instruction, GATHERED_OBJECTS_CAPTURE)?;
                each(scope, visited, binding, |scope, item| {
                    let count = number(lowering, scope, amount)?;
                    accepted_payment::counted_sacrifice(
                        lowering,
                        scope,
                        item,
                        (player, filter),
                        (count, set),
                    )
                })?;
                take(scope, Some(set), None);
                Ok(())
            }
        }
    }
}

fn number(lowering: &mut Lowering, scope: &mut Scope, amount: &ir::Expr) -> Lowered<Register> {
    lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })
}

/// The set of one step: each step is its own event.
fn set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    first: u16,
) -> Lowered<u16> {
    receipt::gathered_set(scope, first, ValueType::ObjectSet).ok_or_else(|| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        )
    })
}

/// What the visits gathered goes as one event.
fn take(scope: &mut Scope, sacrifices: Option<u16>, discards: Option<u16>) {
    accepted_payment::take_gathered(
        scope,
        Taken {
            sacrifices,
            discards,
        },
    );
}

/// The players of the next step.
fn visit(lowering: &mut Lowering, scope: &mut Scope, domain: &ir::PlayerSet) -> Lowered<Visited> {
    lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })
}

/// One player's change of life, for all players as one event.
fn life_step(
    lowering: &mut Lowering,
    scope: &mut Scope,
    visited: Visited,
    binding: u32,
    step: &ir::Instruction,
) -> Lowered<()> {
    let program = ir::Program {
        instructions: vec![step.clone()],
    };
    scope.emitter.open_block();
    let lowered = each(scope, visited, binding, |scope, _| {
        lowering.field("body", |lowering| lower_program(lowering, scope, &program))
    });
    let mut operations = scope.emitter.close_block();
    lowered?;
    // The visit ends with the loop over the players.
    let players = operations.pop();
    for operation in operations {
        scope.emitter.push(operation);
    }
    if let Some(players) = players {
        scope.emitter.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![players],
        });
    }
    Ok(())
}

/// Visit each player with the loop's name for the player bound.
fn each(
    scope: &mut Scope,
    visited: Visited,
    binding: u32,
    emit: impl FnOnce(&mut Scope, Register) -> Lowered<()>,
) -> Lowered<()> {
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        let lowered = emit(scope, item);
        scope.loop_player = None;
        lowered
    })
}
