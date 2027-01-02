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
    IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, QueryKind, Register,
    ValueType,
};

use crate::gather::Gather as _;

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment;
use super::{body, flow, hands, loop_takers, objects, operation, players, receipt};

/// What the accepting players do at one instruction of the offer.
enum Step<'a> {
    /// All of them discard their hands at once.
    Hands(&'a ir::Instruction),
    /// Each chooses one card in turn order, and all cards go at once.
    Card(&'a ir::Instruction),
    /// Each draws or scries, in turn order.
    Own(&'a ir::Instruction),
    /// Each draws one card in turn order, and the draw triggers an ability.
    /// It waits for the end of the resolution (rule 603.12).
    DrawAndTrigger([&'a ir::Instruction; 2]),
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
    /// Each puts counters on a creature or other permanent of their own that
    /// they choose as they answer, or on each of those. All counters are put
    /// with one instruction.
    Counters(Counters<'a>),
}

/// The counters that each accepting player puts on their own permanents.
struct Counters<'a> {
    instruction: &'a ir::Instruction,
    result: &'a ir::ResultId,
    placement: &'a ir::CounterPlacement,
    /// The permanents that the player can put them on.
    objects: &'a ir::ObjectSet,
    /// The player chooses one of them. Otherwise each takes the counters.
    one: bool,
}

impl<'a> Step<'a> {
    /// Whether the player chooses what to give up as they answer.
    fn chooses(&self) -> bool {
        match self {
            Self::Card(_) | Self::Sacrifice { .. } | Self::Counters(_) => true,
            Self::Hands(_)
            | Self::Own(_)
            | Self::DrawAndTrigger(_)
            | Self::Create(_)
            | Self::ShuffleAll(_) => false,
        }
    }

    fn instructions(&self) -> Vec<&'a ir::Instruction> {
        match self {
            Self::Hands(instruction)
            | Self::Card(instruction)
            | Self::Own(instruction)
            | Self::Create(instruction)
            | Self::Sacrifice { instruction, .. } => vec![*instruction],
            Self::ShuffleAll(pair) | Self::DrawAndTrigger(pair) => pair.to_vec(),
            Self::Counters(counters) => vec![counters.instruction],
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
    let mut rest = offer.instructions.as_slice();
    while let [first, after @ ..] = rest {
        if let [next, later @ ..] = after
            && triggers_on_draw(first, next, binding)
        {
            steps.push(Step::DrawAndTrigger([first, next]));
            rest = later;
        } else {
            steps.push(step(first, binding)?);
            rest = after;
        }
    }
    // What a player gives up is chosen with the answer, so no earlier step can
    // change what it comes from.
    steps
        .iter()
        .skip(1)
        .all(|step| !step.chooses())
        .then_some(steps)
}

/// "May draw a card. Whenever a card is drawn this way, ...": the trigger names
/// this draw. A draw of several cards would trigger for each of them.
fn triggers_on_draw(first: &ir::Instruction, next: &ir::Instruction, binding: u32) -> bool {
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                amount: ir::Expr::Constant(1),
            },
    } = first
    else {
        return false;
    };
    let ir::Instruction::Effect {
        operation:
            ir::Operation::ReflexiveTrigger {
                performed: Some(performed),
                ..
            },
        ..
    } = next
    else {
        return false;
    };
    player.0 == binding && result.0 != u32::MAX && performed.0 == result.0
}

/// A step that the players can do after all of them have answered. Each number
/// is printed, so no player's step reads what an earlier player did.
fn step(instruction: &ir::Instruction, binding: u32) -> Option<Step<'_>> {
    let ir::Instruction::Effect { operation, result } = instruction else {
        return None;
    };
    if let ir::Operation::PutCounters { placements } = operation {
        return own_counters(instruction, result, placements, binding).map(Step::Counters);
    }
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
    if let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
        amount: ir::Expr::Aggregate { objects, .. },
    } = operation
    {
        return (player.0 == binding && no_draw_changes(objects)).then_some(Step::Own(instruction));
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

/// Whether no discard of a hand and no draw changes these objects: they are
/// on the battlefield or in the command zone, so each player's number is the
/// same whenever it is read.
fn no_draw_changes(objects: &ir::ObjectSet) -> bool {
    let apart = |objects: &ir::ObjectSet| {
        matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield | ir::EventZone::Command),
                ..
            }
        )
    };
    if let ir::ObjectSet::Union(parts) = objects {
        parts.iter().all(apart)
    } else {
        apart(objects)
    }
}

/// A printed number of counters on permanents that the loop player controls.
fn own_counters<'a>(
    instruction: &'a ir::Instruction,
    result: &'a ir::ResultId,
    placements: &'a [ir::CounterPlacement],
    binding: u32,
) -> Option<Counters<'a>> {
    let [placement] = placements else {
        return None;
    };
    let ir::Recipients::Objects(
        objects @ ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter,
        },
    ) = &placement.recipients
    else {
        return None;
    };
    if !matches!(placement.amount, ir::Expr::Constant(_)) || !controlled_by(filter, binding) {
        return None;
    }
    let one = match &placement.selection {
        None => false,
        Some(selection) => {
            let own = matches!(&selection.player, ir::PlayerRef::Bound(id) if id.0 == binding);
            let single = matches!(
                selection.count,
                ir::Count::Exactly(ir::Expr::Constant(1))
                    | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
            );
            if !own || !single {
                return None;
            }
            true
        }
    };
    Some(Counters {
        instruction,
        result,
        placement,
        objects,
        one,
    })
}

/// Whether the filter keeps only permanents of the loop player.
fn controlled_by(filter: &ir::ObjectFilter, binding: u32) -> bool {
    let own = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::ControlledBy(
            ir::PlayerSet::One(ir::PlayerRef::Bound(player))) if player.0 == binding)
    };
    if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(own)
    } else {
        own(filter)
    }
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

/// The name of a set of objects that the offer gathers over its players, when
/// a step needs one.
fn gathered_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (first, needed): (u16, bool),
) -> Lowered<Option<u16>> {
    if !needed {
        return Ok(None);
    }
    match receipt::gathered_set(scope, first, ValueType::ObjectSet) {
        Some(tag) => Ok(Some(tag)),
        None => Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        )),
    }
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
        Step::Hands(_)
        | Step::Card(_)
        | Step::Own(_)
        | Step::DrawAndTrigger(_)
        | Step::Create(_)
        | Step::ShuffleAll(_)
        | Step::Counters(_) => None,
    });
    let counters = steps.iter().find_map(|step| match step {
        Step::Counters(counters) => Some(counters),
        Step::Hands(_)
        | Step::Card(_)
        | Step::Own(_)
        | Step::DrawAndTrigger(_)
        | Step::Create(_)
        | Step::ShuffleAll(_)
        | Step::Sacrifice { .. } => None,
    });
    let countered = gathered_objects(
        lowering,
        scope,
        instruction,
        (GATHERED_OBJECTS_CAPTURE, counters.is_some()),
    )?;
    let chooser = ir::PlayerRef::Bound(ir::LoopBinding(binding));
    let permanents = gathered_objects(
        lowering,
        scope,
        instruction,
        (GATHERED_OBJECTS_CAPTURE, sacrificed.is_some()),
    )?;
    let takes_card = steps.iter().any(|step| matches!(step, Step::Card(_)));
    let cards = gathered_objects(
        lowering,
        scope,
        instruction,
        (GATHERED_DISCARDS_CAPTURE, takes_card),
    )?;
    let mut lowered = Ok(());
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        if lowered.is_err() {
            return;
        }
        lowered = (|| {
            scope.loop_player = Some((binding, item));
            // The permanents of the player that can take counters.
            let own = counters
                .map(|counters| candidates(lowering, scope, counters.objects))
                .transpose()?;
            // A player who has nothing to give up cannot choose to (rule
            // 608.2d).
            let can = match (sacrificed, counters, own) {
                (Some(filter), _, _) => Some(accepted_payment::can_sacrifice(
                    lowering,
                    scope,
                    (&chooser, filter),
                )?),
                (None, Some(counters), Some(own)) => counters.one.then(|| holds_one(scope, own)),
                (None, _, _) => cards.map(|_| loop_takers::holds_a_card(scope, item)),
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
                (_, _, None) => {
                    if let (Some(counters), Some(own), Some(countered)) = (counters, own, countered)
                    {
                        let taken = if counters.one {
                            super::choose::select(scope, item, own, 1, true)
                        } else {
                            own
                        };
                        scope.emitter.push(Operation::Capture {
                            capture_tag: countered,
                            value: taken,
                        });
                    }
                    Ok(())
                }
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
    if let Some(last) = steps.last().and_then(|step| step.instructions().pop()) {
        scope.participation.shuffled(last, binding, set);
    }
    for step in steps {
        // The players who accept are the players who do each step.
        for instruction in step.instructions() {
            scope.participation.players(instruction, accepted);
        }
        let mark = scope.emitter.mark();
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
            Step::Counters(counters) => {
                if let Some(tag) = countered {
                    let set = receipt::load(scope, tag, ValueType::ObjectSet);
                    put_counters(lowering, scope, counters, set)?;
                }
            }
            Step::ShuffleAll(_) => {
                super::player_loop::shuffle_hands_and_graveyards(scope, accepted);
            }
            Step::Own(_) | Step::DrawAndTrigger(_) | Step::Create(_) => {
                let creates = matches!(step, Step::Create(_));
                let program = ir::Program {
                    instructions: step.instructions().into_iter().cloned().gather(),
                };
                let item = scope.emitter.register(ValueType::Player);
                scope.emitter.open_block();
                scope.loop_player = Some((binding, item));
                let lowered = lowering.field("body", |lowering| {
                    if let [single] = program.instructions.as_slice() {
                        body::lower_instruction(lowering, scope, std::slice::from_ref(single))
                            .map(drop)
                    } else {
                        body::lower_program(lowering, scope, &program)
                    }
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
        // A later "discarded this way" reads what all players gave up.
        if let Step::Hands(ir::Instruction::Effect { result, operation })
        | Step::Card(ir::Instruction::Effect { result, operation })
        | Step::Sacrifice {
            instruction: ir::Instruction::Effect { result, operation },
            ..
        } = step
        {
            super::performed::note(scope, result.0, operation, mark);
        }
    }
    Ok(())
}

/// The objects of a printed set of the loop player.
fn candidates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    let lowered = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, printed)
    })?;
    let objects::Objects::Set(set, _) = lowered else {
        return Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Slot("offered recipients"),
        ));
    };
    Ok(set)
}

fn holds_one(scope: &mut Scope, objects: Register) -> Register {
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![objects],
    });
    let one = scope.emitter.constant(1);
    let holds = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: holds,
        left: size,
        right: one,
        comparison: IntegerComparison::GreaterThanOrEqual,
    });
    holds
}

/// Put the counters on everything that the accepting players named, with the
/// ordinary owner of the instruction. A later instruction reads the same set
/// as the objects that "had counters put on them this way".
fn put_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    counters: &Counters<'_>,
    set: Register,
) -> Lowered<()> {
    let result = counters.result.0;
    let mut placement = counters.placement.clone();
    placement.recipients =
        ir::Recipients::Objects(ir::ObjectSet::Selected(counters.result.clone()));
    placement.selection = None;
    let program = ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: ir::ResultId(u32::MAX),
            operation: ir::Operation::PutCounters {
                placements: vec![placement],
            },
        }],
    };
    let earlier = scope
        .selections
        .insert(result, (set, MAXIMUM_BOUNDED_ITEMS));
    let lowered = lowering.field("body", |lowering| {
        body::lower_program(lowering, scope, &program)
    });
    match earlier {
        Some(earlier) => scope.selections.insert(result, earlier),
        None => scope.selections.remove(&result),
    };
    lowered?;
    scope
        .affected_sets
        .insert(result, (set, MAXIMUM_BOUNDED_ITEMS));
    Ok(())
}
