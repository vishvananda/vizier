//! Whole-hand transfers and the following draw. A replacement can change
//! the number of cards moved, so a receipt is distinct from a hand size.
use ir::{EventZone, Expr, Instruction, ObjectSet, Operation, PlayerRef, PlayerSet};
use oracle_ir_grammar::model::ir;
use vizier_rules::{HandShufflePlayers, MAXIMUM_BOUNDED_ITEMS, ProgramKind};

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

#[path = "hand_resource_payments.rs"]
mod payments;
#[path = "hand_resources.rs"]
mod resources;

/// The iterator binding is local to each instruction. Two visits to all
/// players need not use the same binding number.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Visit {
    All(u32),
    Controller,
}

impl Visit {
    fn body(instruction: &Instruction) -> Option<(Self, &[Instruction])> {
        if let Instruction::ForEachPlayer {
            players: PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        } = instruction
        {
            Some((Self::All(binding.0), &body.instructions))
        } else if matches!(instruction, Instruction::Effect { .. }) {
            Some((Self::Controller, std::slice::from_ref(instruction)))
        } else {
            None
        }
    }

    fn binds(self, player: &PlayerRef) -> bool {
        match self {
            Self::All(id) => matches!(player, PlayerRef::Bound(p) if p.0==id),
            Self::Controller => matches!(player, PlayerRef::AbilityController),
        }
    }

    fn recipient(self, players: &PlayerSet) -> bool {
        matches!(players, PlayerSet::One(player) if self.binds(player))
    }

    fn zone(self, objects: &ObjectSet) -> Option<&EventZone> {
        let ObjectSet::Zone {
            scope:
                ir::ZoneScope::Players {
                    players: PlayerSet::One(player),
                    zone,
                },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        } = objects
        else {
            return None;
        };
        self.binds(player).then_some(zone)
    }
}

/// The draw instruction consumes either a fixed amount, an entire move,
/// or the portion of a move attributable to the player being visited.
#[derive(Clone, Copy)]
pub(crate) enum Transfer {
    DiscardAll,
    ShuffleAllWithGraveyards,
    ShuffleHands(u32),
    ShuffleController(u32),
    DiscardController(u32),
}

/// Whether the player that `binding` names discards their whole hand.
pub(super) fn discards_own_hand(operation: &Operation, binding: u32) -> bool {
    let visit = Visit::All(binding);
    matches!(
        operation,
        Operation::Discard {
            players: PlayerSet::One(player),
            amount: Expr::CountObjects(hand),
            random: false,
        } if visit.binds(player) && matches!(visit.zone(hand), Some(EventZone::Hand))
    )
}

/// "Discard your hand".
pub(super) fn discards_controller_hand(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::Discard {
            players: PlayerSet::One(player),
            amount: Expr::CountObjects(hand),
            random: false,
        } if Visit::Controller.binds(player)
            && matches!(Visit::Controller.zone(hand), Some(EventZone::Hand))
    )
}

pub(crate) fn transfer(instruction: &Instruction) -> Option<Transfer> {
    let (visit, steps) = Visit::body(instruction)?;
    let [Instruction::Effect { operation, result }, rest @ ..] = steps else {
        return None;
    };
    if let Operation::Discard {
        players: PlayerSet::One(player),
        amount: Expr::CountObjects(hand),
        random: false,
    } = operation
        && visit.binds(player)
        && matches!(visit.zone(hand), Some(EventZone::Hand))
        && rest.is_empty()
    {
        return match visit {
            Visit::All(_) => Some(Transfer::DiscardAll),
            Visit::Controller => {
                (result.0 != u32::MAX).then_some(Transfer::DiscardController(result.0))
            }
        };
    }
    let Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Library {
                position,
                order: ir::MovementOrder::DestinationDefault,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !qualifiers.is_empty() || !arrival.states.is_empty() || !arrival.counters.is_empty() {
        return None;
    }
    if matches!(position, ir::LibraryPosition::Shuffled)
        && rest.is_empty()
        && matches!(visit.zone(objects), Some(EventZone::Hand))
        && result.0 != u32::MAX
    {
        return Some(match visit {
            Visit::All(_) => Transfer::ShuffleHands(result.0),
            Visit::Controller => Transfer::ShuffleController(result.0),
        });
    }
    if matches!(visit, Visit::All(_))
        && matches!(position, ir::LibraryPosition::Top)
        && let ObjectSet::Union(zones) = objects
        && let [a, b] = zones.as_slice()
        && matches!(
            (visit.zone(a)?, visit.zone(b)?),
            (EventZone::Hand, EventZone::Graveyard) | (EventZone::Graveyard, EventZone::Hand)
        )
        && let [
            Instruction::Effect {
                operation:
                    Operation::Shuffle {
                        players: PlayerSet::One(player),
                        excluding: None,
                    },
                ..
            },
        ] = rest
        && visit.binds(player)
    {
        return Some(Transfer::ShuffleAllWithGraveyards);
    }
    None
}

fn controller_result(objects: &ObjectSet, result: u32) -> bool {
    matches!(objects,ObjectSet::Transition{phase:ir::ObjectPhase::Before,result:id} if id.0==result)
}

impl Transfer {
    pub(crate) fn draw_from_receipt(self, instruction: &Instruction) -> Option<u16> {
        let (visit, steps) = Visit::body(instruction)?;
        let [
            Instruction::Effect {
                operation:
                    Operation::Draw {
                        players: PlayerSet::One(player),
                        amount,
                    },
                ..
            },
        ] = steps
        else {
            return None;
        };
        if !visit.binds(player) {
            return None;
        }
        match (self, visit, amount) {
            (Self::ShuffleHands(result), Visit::All(_), Expr::CountObjects(objects))
                if matches!(objects.as_ref(),
                ObjectSet::MovedBy{phase:ir::ObjectPhase::Before,result:id,player} if id.0==result && visit.binds(player)) =>
            {
                Some(0)
            }
            // The same player draws once per committed departure. A plain
            // count and a count plus a bonus use the same discard receipt.
            (
                Self::ShuffleController(result) | Self::DiscardController(result),
                Visit::Controller,
                Expr::CountObjects(objects),
            ) if controller_result(objects, result) => Some(0),
            (Self::DiscardController(result), Visit::Controller, Expr::Add(a, b)) => {
                let ((Expr::CountObjects(objects), Expr::Constant(n))
                | (Expr::Constant(n), Expr::CountObjects(objects))) = (a.as_ref(), b.as_ref())
                else {
                    return None;
                };
                controller_result(objects, result).then_some(())?;
                u16::try_from(*n)
                    .ok()
                    .filter(|n| *n <= MAXIMUM_BOUNDED_ITEMS)
            }
            _ => None,
        }
    }
}

/// "Up to" is a choice of a quantity per recipient. A shortfall is
/// measured against each player's own successful draws (rule 121.2).
fn bounded_draws(
    scope: &Scope,
    steps: &[Instruction],
) -> Option<vizier_content_magic::bounded_player_draws::Terms> {
    use vizier_content_magic::bounded_player_draws::Terms;
    let [
        Instruction::ForEachPlayer {
            players,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
        rest @ ..,
    ] = steps
    else {
        return None;
    };
    let [
        Instruction::Effect {
            operation:
                Operation::DrawUpTo {
                    players: PlayerSet::One(PlayerRef::Bound(recipient)),
                    amount: Expr::Constant(limit),
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if binding.0 != recipient.0 {
        return None;
    }
    let others = matches!(players, PlayerSet::OthersThan(PlayerRef::AbilityController));
    if !others && !matches!(players, PlayerSet::All) {
        return None;
    }
    let life_per_undrawn_card = match rest {
        [] if scope.resolution == Resolution::Triggered && scope.source_entry => 0,
        [
            Instruction::Effect {
                operation:
                    Operation::GainLife {
                        players: PlayerSet::All,
                        amount: Expr::Multiply(rate, missing),
                    },
                ..
            },
        ] if !others && scope.resolution == Resolution::Spell && result.0 != u32::MAX => {
            let (Expr::Constant(rate), Expr::Subtract(maximum, actual)) =
                (rate.as_ref(), missing.as_ref())
            else {
                return None;
            };
            let (Expr::Constant(n), Expr::CountObjects(cards)) =
                (maximum.as_ref(), actual.as_ref())
            else {
                return None;
            };
            if n != limit
                || !matches!(cards.as_ref(), ObjectSet::MovedBy {
                player: PlayerRef::Acting, phase: ir::ObjectPhase::After, result: drawn,
            } if drawn.0 == result.0)
            {
                return None;
            }
            u16::try_from(*rate).ok().filter(|rate| *rate != 0)?
        }
        _ => return None,
    };
    let terms = Terms {
        maximum: u16::try_from(*limit).ok()?,
        other_players_only: others,
        life_per_undrawn_card,
    };
    terms.valid().then_some(terms)
}

/// The payment interpreter resumes each stage, including earlier decisions
/// by other players, only for a complete sequence of resource phases.
pub(super) fn resource_payments(program: &ir::Program) -> Option<super::NodeBody> {
    payments::program(&program.instructions).map(super::NodeBody::from_program)
}

/// The engine records the number moved while applying the transfer and
/// resumes each player's draw in turn order. Reuse the same IR constructors.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    use crate::compiler_hand_reset as reset;
    super::discard_share::expect(scope, body);
    // The player loop owner moves every hand. The number that the draw reads
    // afterwards is read here, before the first discard.
    if let [movement, draw, ..] = body.instructions.as_slice()
        && matches!(transfer(movement), Some(Transfer::DiscardAll))
        && let Some(amount) = most_discarded(draw)
    {
        return read_greatest_hand(lowering, scope, amount).err().map(Err);
    }
    if scope.extent != Extent::Whole
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
        || scope.resolution == Resolution::Other
    {
        return None;
    }
    let kind = if scope.resolution == Resolution::Triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    let program = if scope.resolution == Resolution::Spell
        && let Some(program) = resources::program(&body.instructions)
    {
        if !program.parameters.is_empty() {
            scope.controller();
        }
        program
    } else if let Some(terms) = bounded_draws(scope, &body.instructions) {
        scope.controller();
        vizier_content_magic::bounded_player_draws::program(kind, terms)
    } else {
        let [movement, draw] = body.instructions.as_slice() else {
            return None;
        };
        // The hand moves commit before the draws, also for an ability.
        match transfer(movement)? {
            // The player loop owner moves every hand. What follows it lowers
            // by itself.
            Transfer::DiscardAll | Transfer::ShuffleAllWithGraveyards => return None,
            transfer @ (Transfer::ShuffleHands(_) | Transfer::ShuffleController(_)) => {
                transfer.draw_from_receipt(draw)?;
                let players = if matches!(transfer, Transfer::ShuffleController(_)) {
                    scope.controller();
                    HandShufflePlayers::AbilityController
                } else {
                    HandShufflePlayers::All
                };
                reset::shuffle_hand_then_draw_program(players, kind)
            }
            transfer @ Transfer::DiscardController(_) => {
                let bonus = transfer.draw_from_receipt(draw)?;
                scope.controller();
                vizier_rules::hand_discard_restock_program(kind, bonus)?
            }
        }
    };
    Some(if scope.emitter.emit_sole_program(program) {
        Ok(())
    } else {
        Err(lowering.refuse("Program", body, NodeCapability::Slot("whole-hand transfer")))
    })
}

/// "Draws cards equal to the greatest number of cards a player discarded this
/// way", after each player discards their hand.
fn most_discarded(draw: &Instruction) -> Option<&Expr> {
    let Instruction::Effect {
        operation: Operation::Draw { amount, .. },
        ..
    } = draw
    else {
        return None;
    };
    matches!(amount, Expr::Game(ir::GameValue::MostDiscardedThisWay)).then_some(amount)
}

/// Each player discards every card of their hand, so the greatest number that
/// one player discards is the greatest hand size before the first discard.
/// This holds only while no effect can stop a discard (see `sets53_tests`).
fn read_greatest_hand(lowering: &mut Lowering, scope: &mut Scope, amount: &Expr) -> Lowered<()> {
    let greatest = super::player_extreme::among(
        lowering,
        scope,
        amount,
        &PlayerSet::All,
        &ir::PlayerNumber::CardsInHand,
        &ir::Aggregation::Maximum,
    )?;
    scope.most_discarded = Some(greatest);
    Ok(())
}

#[test]
fn each_draw_reads_its_own_players_move() {
    let draw = |recipient: u32, owner: u32, result: u32, phase: &str| -> Instruction {
        serde_json::from_value(serde_json::json!({
            "kind":"ForEachPlayer","args":{
                "binding":4,"players":{"kind":"All"},"starting_with":null,"in_chosen_direction":false,
                "body":{"instructions":[{"kind":"Effect","args":{
                    "result":0,"operation":{"kind":"Draw","args":{
                        "players":{"kind":"One","args":{"kind":"Bound","args":recipient}},
                        "amount":{"kind":"CountObjects","args":{"kind":"MovedBy","args":{
                            "phase":phase,"result":result,"player":{"kind":"Bound","args":owner}
                        }}}
                    }}
                }}]}
            }
        })).unwrap()
    };
    let receipt = Transfer::ShuffleHands(8);
    assert_eq!(receipt.draw_from_receipt(&draw(4, 4, 8, "Before")), Some(0));
    for wrong in [
        draw(2, 4, 8, "Before"),
        draw(4, 2, 8, "Before"),
        draw(4, 4, 7, "Before"),
        draw(4, 4, 8, "After"),
    ] {
        assert_eq!(receipt.draw_from_receipt(&wrong), None);
    }
}

#[test]
fn controller_restock_counts_only_the_bound_discard() {
    let draw = |recipient: &str, result: u32, phase: &str| -> Instruction {
        serde_json::from_value(serde_json::json!({
            "kind":"Effect","args":{"result":u32::MAX,"operation":{"kind":"Draw","args":{
                "players":{"kind":"One","args":{"kind":recipient}},
                "amount":{"kind":"CountObjects","args":{"kind":"Transition","args":{
                    "phase":phase,"result":result
                }}}
            }}}
        }))
        .unwrap()
    };
    let receipt = Transfer::DiscardController(5);
    assert_eq!(
        receipt.draw_from_receipt(&draw("AbilityController", 5, "Before")),
        Some(0)
    );
    for wrong in [
        draw("AbilityController", 6, "Before"),
        draw("AbilityController", 5, "After"),
        draw("Active", 5, "Before"),
    ] {
        assert_eq!(receipt.draw_from_receipt(&wrong), None);
    }
}
