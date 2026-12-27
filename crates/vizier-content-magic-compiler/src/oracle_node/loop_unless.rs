//! "... unless that player pays" for each player of a loop. In turn order each
//! player decides whether to pay, and a player who does not pay chooses what
//! the consequence takes (rules 101.4, 118.12a and 608.2e). A visit changes
//! no zone and no life total: it adds the chosen permanents, the chosen cards
//! and the players who lose life to what the loop gathers. After the last
//! choice one event takes each gathered set, in the order of the printed
//! instructions (rule 608.2f). Mana is paid in its visit.
//!
//! Work: one scan of each player's candidates in its visit, and one pass over
//! each gathered set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_DISCARDS_CAPTURE, GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment::{self, Taken};
use super::flow::{Payment, tests_payment};
use super::{body, players, receipt};

/// One instruction of the consequence, by the player who did not pay.
enum Unpaid<'a> {
    LoseLife(i64),
    Sacrifice {
        filter: &'a ir::ObjectFilter,
        count: u16,
    },
    Discard {
        count: u16,
    },
    /// The controller creates tokens, once for this player.
    Create(&'a ir::Instruction),
}

/// The lowering of a loop whose body offers its player a payment and takes
/// something from a player who does not pay. The result is `None` for every
/// other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if let [
        payment @ ir::Instruction::Effect {
            operation:
                ir::Operation::PayCost {
                    player: player @ ir::PlayerRef::Bound(payer),
                    cost,
                    optional: true,
                },
            ..
        },
    ] = body.instructions.as_slice()
        && payer.0 == binding
    {
        return offered_only(lowering, scope, (payment, domain, binding), (player, cost));
    }
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: player @ ir::PlayerRef::Bound(payer),
                    cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if payer.0 != binding
        || tests_payment(condition, result) != Some(true)
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let pair = Payment {
        receipt: result.0,
        player,
        cost,
        optional: true,
        negated: true,
        then,
        otherwise,
        last: false,
    };
    Some(offered(
        lowering,
        scope,
        instruction,
        domain,
        binding,
        &pair,
    ))
}

/// "Each player may pay ...": the loop records who paid, for the later
/// instructions that ask, and takes what the payments give up in one event.
fn offered_only(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (instruction, domain, binding): (&ir::Instruction, &ir::PlayerSet, u32),
    (player, cost): (&ir::PlayerRef, &ir::Cost),
) -> Option<Lowered<()>> {
    if !offers_to(scope, domain) {
        return None;
    }
    let ir::Instruction::Effect { result, .. } = instruction else {
        return None;
    };
    let nothing = ir::Program {
        instructions: Vec::new(),
    };
    let pair = Payment {
        receipt: result.0,
        player,
        cost,
        optional: true,
        negated: false,
        then: &nothing,
        otherwise: &nothing,
        last: false,
    };
    if !accepted_payment::gathers(lowering, scope, &pair) {
        return None;
    }
    let set = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)?;
    let visited = match lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    }) {
        Ok(visited) => visited,
        Err(error) => return Some(Err(error)),
    };
    let mut taken = Taken::default();
    let lowered =
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
            scope.loop_player = Some((binding, item));
            // `gathers` has accepted the cost.
            let lowered = accepted_payment::gathering(
                lowering,
                scope,
                &pair,
                Taken::default(),
                (
                    &|_, scope| {
                        scope.emitter.push(Operation::Capture {
                            capture_tag: set,
                            value: item,
                        });
                        Ok(())
                    },
                    &|_, _| Ok(()),
                ),
            );
            scope.loop_player = None;
            lowered.map(|paid| {
                paid.map(|paid| {
                    taken = paid;
                })
            })
        })?;
    Some(lowered.map(|()| {
        accepted_payment::take_gathered(scope, taken);
        let payers = receipt::load(scope, set, ValueType::PlayerSet);
        scope.participation.players(instruction, payers);
    }))
}

/// Whether the loop can offer a payment to each player of `domain`.
fn offers_to(scope: &Scope, domain: &ir::PlayerSet) -> bool {
    matches!(
        domain,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..) | ir::PlayerSet::OthersThan(..)
    ) && matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) && scope.loop_player.is_none()
}

fn unpaid(instruction: &ir::Instruction, binding: u32) -> Option<Unpaid<'_>> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    let loop_player = |players: &ir::PlayerSet| matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding);
    let number = |count: i64| {
        u16::try_from(count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
    };
    // "You create a token unless that player ...".
    if let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        ..
    } = operation
    {
        return Some(Unpaid::Create(instruction));
    }
    if let ir::Operation::LoseLife {
        players,
        amount: ir::Expr::Constant(amount),
    } = operation
    {
        return (loop_player(players) && *amount > 0).then_some(Unpaid::LoseLife(*amount));
    }
    if let ir::Operation::Discard {
        players,
        amount: ir::Expr::Constant(amount),
        random: false,
    } = operation
    {
        return number(*amount)
            .filter(|_| loop_player(players))
            .map(|count| Unpaid::Discard { count });
    }
    let ir::Operation::Sacrifice {
        players,
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose:
            Some(
                ir::Count::AsManyAsCan(ir::Expr::Constant(count))
                | ir::Count::Exactly(ir::Expr::Constant(count)),
            ),
    } = operation
    else {
        return None;
    };
    number(*count)
        .filter(|_| loop_player(players))
        .map(|count| Unpaid::Sacrifice { filter, count })
}

fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    pair: &Payment<'_>,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)))
    };
    if !matches!(
        domain,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..) | ir::PlayerSet::OthersThan(..)
    ) {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine("an offer to a selected set of players"),
        ));
    }
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.loop_player.is_some()
    {
        return refuse(lowering, "decision inside a player loop");
    }
    let mut consequences = Vec::with_capacity(pair.then.instructions.len());
    // What the payments of the kind of a consequence give up goes with the
    // first such consequence.
    let mut into = Taken::default();
    for step in &pair.then.instructions {
        let Some(consequence) = unpaid(step, binding) else {
            return refuse(lowering, "steps of one player inside a player loop");
        };
        let (first, value_type) = match consequence {
            Unpaid::LoseLife(_) | Unpaid::Create(_) => {
                (GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
            }
            Unpaid::Sacrifice { .. } => (GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet),
            Unpaid::Discard { .. } => (GATHERED_DISCARDS_CAPTURE, ValueType::ObjectSet),
        };
        // Each instruction has its own set: it is its own event.
        let Some(set) = receipt::gathered_set(scope, first, value_type) else {
            return refuse(lowering, receipt::GATHERED_SETS_SPENT);
        };
        match consequence {
            Unpaid::LoseLife(_) | Unpaid::Create(_) => {}
            Unpaid::Sacrifice { .. } => {
                into.sacrifices.get_or_insert(set);
            }
            Unpaid::Discard { .. } => {
                into.discards.get_or_insert(set);
            }
        }
        consequences.push((consequence, set));
    }
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let mut taken = Taken::default();
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        let refused: &dyn Fn(&mut Lowering, &mut Scope) -> Lowered<()> = &|lowering, scope| {
            for (consequence, set) in &consequences {
                match consequence {
                    Unpaid::LoseLife(_) | Unpaid::Create(_) => {
                        scope.emitter.push(Operation::Capture {
                            capture_tag: *set,
                            value: item,
                        });
                    }
                    Unpaid::Sacrifice { filter, count } => accepted_payment::forced_sacrifice(
                        lowering,
                        scope,
                        item,
                        (pair.player, filter),
                        (*count, *set),
                    )?,
                    Unpaid::Discard { count } => {
                        accepted_payment::forced_discard(lowering, scope, item, (*count, *set))?;
                    }
                }
            }
            Ok(())
        };
        let lowered =
            accepted_payment::gathering(lowering, scope, pair, into, (&|_, _| Ok(()), refused));
        scope.loop_player = None;
        lowered.map(|paid| {
            paid.map(|paid| {
                taken = paid;
            })
        })
    })
    .unwrap_or_else(|| refuse(lowering, "payment gathered from several players"))?;
    // Each instruction is one event, in the printed order. What only the
    // payments take follows.
    for (consequence, set) in &consequences {
        match consequence {
            Unpaid::LoseLife(amount) => lose_life(scope, *set, *amount),
            Unpaid::Create(instruction) => {
                create(lowering, scope, (instruction, binding), *set)?;
            }
            Unpaid::Sacrifice { .. } => accepted_payment::take_gathered(
                scope,
                Taken {
                    sacrifices: Some(*set),
                    discards: None,
                },
            ),
            Unpaid::Discard { .. } => accepted_payment::take_gathered(
                scope,
                Taken {
                    sacrifices: None,
                    discards: Some(*set),
                },
            ),
        }
    }
    let joined = |set: u16| consequences.iter().any(|(_, taken)| *taken == set);
    accepted_payment::take_gathered(
        scope,
        Taken {
            sacrifices: taken.sacrifices.filter(|set| !joined(*set)),
            discards: taken.discards.filter(|set| !joined(*set)),
        },
    );
    Ok(())
}

/// The instruction of the controller, once for each player of the set, all in
/// one event (rule 608.2f).
fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (instruction, binding): (&ir::Instruction, u32),
    set: u16,
) -> Lowered<()> {
    let players = receipt::load(scope, set, ValueType::PlayerSet);
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    scope.loop_player = Some((binding, item));
    let lowered = lowering.field("body", |lowering| {
        body::lower_instruction(lowering, scope, std::slice::from_ref(instruction))
    });
    scope.loop_player = None;
    let operations = scope.emitter.close_block();
    lowered?;
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: players,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        }],
    });
    Ok(())
}

/// The players who did not pay lose the life at the same time (rule 608.2f).
/// A player who left the game during the choices loses none (rule 800.4a), so
/// the event visits the players who are still in it.
fn lose_life(scope: &mut Scope, set: u16, amount: i64) {
    let unpaid = receipt::load(scope, set, ValueType::PlayerSet);
    let present = players::turn_order(scope);
    let item = scope.emitter.register(ValueType::Player);
    let lost = scope.emitter.constant(-amount);
    scope.emitter.require(Capability::LifeChangeProposal);
    let owes = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: present,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: owes,
                    kind: QueryKind::PlayerInSet,
                    inputs: vec![item, unpaid],
                },
                Operation::If {
                    condition: owes,
                    then_operations: vec![Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        inputs: vec![item, lost],
                    }],
                    else_operations: Vec::new(),
                },
            ],
        }],
    });
}
