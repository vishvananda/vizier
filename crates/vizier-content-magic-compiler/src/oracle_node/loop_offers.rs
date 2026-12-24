//! "Each player may ...": every player answers in turn order, and then the
//! players who accepted act (rules 101.4, 608.2d and 608.2e). One loop asks
//! and gathers the players who say yes. Each step of the offer is then done
//! for exactly those players. A hand that leaves is one action of all of them.
//! A draw and a scry are done one player at a time in turn order, which is how
//! the rules do them for several players (121.2c, 701.22c). The work is linear
//! in the players for each step.

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, GATHERED_DISCARDS_CAPTURE, GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment;
use super::{body, flow, hands, loop_takers, operation, players, receipt};

/// What the accepting players do at one instruction of the offer.
enum Step<'a> {
    /// All of them discard their hands at once.
    Hands(&'a ir::Instruction),
    /// Each chooses one card in turn order, and all cards go at once.
    Card(&'a ir::Instruction),
    /// Each draws or scries, in turn order.
    Own(&'a ir::Instruction),
    /// Each creates tokens, all in one event.
    Create(&'a ir::Instruction),
    /// Each chooses a permanent to sacrifice in turn order, and all go at
    /// once.
    Sacrifice {
        instruction: &'a ir::Instruction,
        filter: &'a ir::ObjectFilter,
    },
    /// All of them shuffle their hand and graveyard into their library. The
    /// cards move at once, and then each shuffles.
    ShuffleAll([&'a ir::Instruction; 2]),
}

impl<'a> Step<'a> {
    /// Whether the player chooses what to give up as they answer.
    fn chooses(&self) -> bool {
        match self {
            Self::Card(_) | Self::Sacrifice { .. } => true,
            Self::Hands(_) | Self::Own(_) | Self::Create(_) | Self::ShuffleAll(_) => false,
        }
    }

    fn instructions(&self) -> Vec<&'a ir::Instruction> {
        match self {
            Self::Hands(instruction)
            | Self::Card(instruction)
            | Self::Own(instruction)
            | Self::Create(instruction)
            | Self::Sacrifice { instruction, .. } => vec![*instruction],
            Self::ShuffleAll(pair) => pair.to_vec(),
        }
    }
}

/// The steps of an offer, in order.
fn steps(offer: &ir::Program, binding: u32) -> Option<Vec<Step<'_>>> {
    // The move and the shuffle of a whole hand and graveyard are one step.
    if let [first, second] = offer.instructions.as_slice()
        && matches!(
            hands::transfer(&ir::Instruction::ForEachPlayer {
                players: ir::PlayerSet::All,
                binding: ir::LoopBinding(binding),
                starting_with: None,
                in_chosen_direction: false,
                body: offer.clone(),
            }),
            Some(hands::Transfer::ShuffleAllWithGraveyards)
        )
    {
        return Some(vec![Step::ShuffleAll([first, second])]);
    }
    let mut steps = Vec::with_capacity(offer.instructions.len());
    for instruction in &offer.instructions {
        steps.push(step(instruction, binding)?);
    }
    // What a player gives up is chosen with the answer, so no earlier step can
    // change what it comes from.
    steps
        .iter()
        .skip(1)
        .all(|step| !step.chooses())
        .then_some(steps)
}

/// A step that the players can do after all of them have answered. Each number
/// is printed, so no player's step reads what an earlier player did.
fn step(instruction: &ir::Instruction, binding: u32) -> Option<Step<'_>> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    if hands::discards_own_hand(operation, binding) {
        return Some(Step::Hands(instruction));
    }
    if let ir::Operation::Discard {
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        amount: ir::Expr::Constant(1),
        random: false,
    } = operation
    {
        return (player.0 == binding).then_some(Step::Card(instruction));
    }
    if let ir::Operation::CreateTokens {
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        ..
    }
    | ir::Operation::Keyword {
        actor: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        action: ir::KeywordAction::Investigate { times: None },
    } = operation
    {
        return (player.0 == binding).then_some(Step::Create(instruction));
    }
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        objects:
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter,
            },
        choose:
            Some(
                ir::Count::AsManyAsCan(ir::Expr::Constant(1))
                | ir::Count::Exactly(ir::Expr::Constant(1)),
            ),
    } = operation
    {
        return (player.0 == binding).then_some(Step::Sacrifice {
            instruction,
            filter,
        });
    }
    let (ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        amount: ir::Expr::Constant(_),
    }
    | ir::Operation::Scry {
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        amount: ir::Expr::Constant(_),
    }) = operation
    else {
        return None;
    };
    (player.0 == binding).then_some(Step::Own(instruction))
}

/// The lowering of a loop whose whole body offers each player an action of
/// their own. The result is `None` for every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let (decider, offer, payment) = offer_of(body)?;
    if decider != binding || scope.loop_player.is_some() {
        return None;
    }
    let steps = steps(offer, binding)?;
    Some(offered(
        lowering,
        scope,
        instruction,
        domain,
        binding,
        (&steps, payment),
    ))
}

/// Who is asked, what they are offered, and the payment that names the offer.
/// "Each player may [act]" is printed as an option or as the payment of that
/// action.
fn offer_of(body: &ir::Program) -> Option<(u32, &ir::Program, Option<&ir::Instruction>)> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    if let ir::Instruction::Optional {
        decider: ir::PlayerRef::Bound(decider),
        body: offer,
    } = instruction
    {
        return Some((decider.0, offer, None));
    }
    let ir::Instruction::Effect {
        operation:
            ir::Operation::PayCost {
                player: ir::PlayerRef::Bound(payer),
                cost,
                optional: true,
            },
        ..
    } = instruction
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::Bound(actor),
            body: offer,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    (actor.0 == payer.0).then_some((payer.0, offer, Some(instruction)))
}

fn offered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    (steps, payment): (&[Step<'_>], Option<&ir::Instruction>),
) -> Lowered<()> {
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
    if !super::player_loop::batches_among_effects(scope) {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("decision inside a player loop"),
        ));
    }
    let Some(set) = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let sacrificed = steps.iter().find_map(|step| match step {
        Step::Sacrifice { filter, .. } => Some(*filter),
        Step::Hands(_) | Step::Card(_) | Step::Own(_) | Step::Create(_) | Step::ShuffleAll(_) => {
            None
        }
    });
    let chooser = ir::PlayerRef::Bound(ir::LoopBinding(binding));
    let permanents = if sacrificed.is_some() {
        let Some(permanents) =
            receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
            ));
        };
        Some(permanents)
    } else {
        None
    };
    let cards = if steps.iter().any(|step| matches!(step, Step::Card(_))) {
        let Some(cards) =
            receipt::gathered_set(scope, GATHERED_DISCARDS_CAPTURE, ValueType::ObjectSet)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
            ));
        };
        Some(cards)
    } else {
        None
    };
    let mut lowered = Ok(());
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        if lowered.is_err() {
            return;
        }
        lowered = (|| {
            scope.loop_player = Some((binding, item));
            // A player who has nothing to give up cannot choose to (rule
            // 608.2d).
            let can = match sacrificed {
                Some(filter) => Some(accepted_payment::can_sacrifice(
                    lowering,
                    scope,
                    (&chooser, filter),
                )?),
                None => cards.map(|_| loop_takers::holds_a_card(scope, item)),
            };
            if can.is_some() {
                scope.emitter.open_block();
            }
            let accepted = accepted_payment::ask(scope, item);
            scope.emitter.open_block();
            scope.emitter.push(Operation::Capture {
                capture_tag: set,
                value: item,
            });
            let chosen = match (sacrificed, permanents, cards) {
                (Some(filter), Some(permanents), _) => accepted_payment::forced_sacrifice(
                    lowering,
                    scope,
                    item,
                    (&chooser, filter),
                    (1, permanents),
                ),
                (_, _, Some(cards)) => {
                    accepted_payment::forced_discard(lowering, scope, item, (1, cards))
                }
                (_, _, None) => Ok(()),
            };
            let operations = scope.emitter.close_block();
            scope
                .emitter
                .push(flow::conditional(accepted, false, operations, Vec::new()));
            if let Some(can) = can {
                let operations = scope.emitter.close_block();
                scope
                    .emitter
                    .push(flow::conditional(can, false, operations, Vec::new()));
            }
            chosen
        })();
        scope.loop_player = None;
    });
    lowered?;
    let accepted = receipt::load(scope, set, ValueType::PlayerSet);
    if let Some(payment) = payment {
        scope.participation.players(payment, accepted);
    }
    for step in steps {
        // The players who accept are the players who do each step.
        for instruction in step.instructions() {
            scope.participation.players(instruction, accepted);
        }
        match step {
            Step::Hands(_) => operation::apply(
                scope,
                ActionKind::DiscardHands,
                vec![accepted],
                MAXIMUM_BOUNDED_ITEMS,
            ),
            Step::Card(_) => accepted_payment::take_gathered(
                scope,
                accepted_payment::Taken {
                    sacrifices: None,
                    discards: cards,
                },
            ),
            Step::Sacrifice { .. } => accepted_payment::take_gathered(
                scope,
                accepted_payment::Taken {
                    sacrifices: permanents,
                    discards: None,
                },
            ),
            Step::ShuffleAll(_) => {
                super::player_loop::shuffle_hands_and_graveyards(scope, accepted);
            }
            Step::Own(instruction) | Step::Create(instruction) => {
                let creates = matches!(step, Step::Create(_));
                let item = scope.emitter.register(ValueType::Player);
                scope.emitter.open_block();
                scope.loop_player = Some((binding, item));
                let lowered = lowering.field("body", |lowering| {
                    body::lower_instruction(lowering, scope, std::slice::from_ref(*instruction))
                });
                scope.loop_player = None;
                let operations = scope.emitter.close_block();
                lowered?;
                let each = Operation::ForEach {
                    collection: accepted,
                    item,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations,
                };
                scope.emitter.push(if creates {
                    Operation::Simultaneous {
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                        operations: vec![each],
                    }
                } else {
                    each
                });
            }
        }
    }
    Ok(())
}
