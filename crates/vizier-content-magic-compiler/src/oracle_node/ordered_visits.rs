//! The player loops that run one whole visit after another: a player does the
//! whole body, and then the next one starts. The engine keeps the waiting
//! visit, so a visit can ask a question, and a later visit sees what an
//! earlier one did.
//!
//! This is not the ordinary order. Rules 101.4 and 608.2e make the choices of
//! all players for one instruction first and then do that instruction for all
//! of them at the same time. Each [`Whole`] names why a body leaves that
//! order. Every other body keeps the ordinary order and its owner.
//!
//! Work: one visit for each player, and a first pass over the players when
//! the set names them by a test.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_PLAYERS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation, Register, SelectorKind,
    ValueType,
};

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::offered;
use super::{joint_step, play_cards, players, receipt};

/// A loop over players whose visits can be ordered.
#[derive(Clone, Copy)]
pub(super) struct Visits<'a> {
    pub instruction: &'a ir::Instruction,
    pub domain: &'a ir::PlayerSet,
    pub binding: u32,
    pub start: Option<Start>,
    pub body: &'a ir::Program,
}

/// Who the visits of a loop start with, when the loop states it. Otherwise
/// the active player is first (rule 101.4).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Start {
    Controller,
    /// The player after the controller in turn order, who is to the left
    /// (rule 103.1).
    AfterController,
    /// The controller, and then on in the direction that this resolution
    /// chose.
    InChosenDirection,
}

impl Start {
    pub(super) fn of(first: &ir::PlayerRef) -> Option<Self> {
        if matches!(first, ir::PlayerRef::AbilityController) {
            return Some(Self::Controller);
        }
        let ir::PlayerRef::Seat {
            of,
            side: ir::SeatSide::Next,
        } = first
        else {
            return None;
        };
        matches!(of.as_ref(), ir::PlayerRef::AbilityController).then_some(Self::AfterController)
    }

    /// The players of the game in turn order from this one, or in the chosen
    /// direction. `None` is a direction that this resolution did not choose.
    pub(super) fn order(self, scope: &mut Scope) -> Option<Register> {
        let controller = scope.controller();
        let inputs = match self {
            Self::Controller => vec![controller],
            Self::AfterController => vec![players::seated(scope, controller, true)],
            Self::InChosenDirection => vec![controller, players::direction_step(scope)?],
        };
        let order = scope.emitter.register(ValueType::PlayerSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: order,
            selector: SelectorKind::PlayersInTurnOrderFrom,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        Some(order)
    }
}

/// Why each visit ends before the next one starts.
#[derive(Clone, Copy)]
enum Whole<'a> {
    /// The text states who is first, so the players do not act at the same
    /// time and rule 101.4 does not apply. A later player knows what the
    /// earlier ones did (ruling of Reality Shaping).
    StatedOrder,
    /// Rule 701.55d: a player chooses and performs the whole option of a
    /// villainous choice, and then the next player chooses.
    Villainous,
    /// A spell that a player may cast during the resolution is put onto the
    /// stack before the next one (rule 608.2g), and a copy that a player makes
    /// or may make, with new targets, is created for one player after another
    /// (rules 608.2f and 707.10). The player can decline it.
    Stack {
        decider: Option<&'a ir::PlayerRef>,
        act: &'a ir::Program,
    },
    /// The player chooses among the cards that their own search found. Each
    /// player ends the search and puts the cards onto the battlefield, and
    /// the next one knows it (ruling of Rootweaver Druid).
    ChoosesAmongFound,
    /// The player looks at cards of their own library and shows some of them.
    /// The next one knows the shown cards (ruling of Explore the Vastlands).
    /// Nothing that a visit moves goes to a zone that a later
    /// visit or a trigger reads for several players together.
    LooksAndShows,
    /// Rule 401.4: each player orders cards within their own library. No
    /// other library changes, so the visits need not act at the same time.
    OrdersLibrary,
    /// Rule 608.2f: the visits act on the same cards, or each visit reads
    /// what it did itself, so they can not be one action.
    Dependent,
}

impl<'a> Whole<'a> {
    fn of(visits: &Visits<'a>) -> Option<Self> {
        let Visits {
            body,
            binding,
            start,
            ..
        } = *visits;
        if villainous(body, binding) {
            return Some(Self::Villainous);
        }
        if let Some((decider, act)) = on_the_stack(binding, body) {
            return Some(Self::Stack { decider, act });
        }
        if start.is_some() {
            return Some(Self::StatedOrder);
        }
        if chooses_among_found(body, binding) {
            return Some(Self::ChoosesAmongFound);
        }
        if looks_and_shows(body, binding) {
            return Some(Self::LooksAndShows);
        }
        (takes_a_shared_card(body)
            || draws_up_to(body, binding)
            || counts_on_own_new_token(body, binding))
        .then_some(Self::Dependent)
    }

    /// A move of such a visit can report its arrival to that visit.
    const fn reports(self) -> bool {
        match self {
            Self::StatedOrder
            | Self::ChoosesAmongFound
            | Self::LooksAndShows
            | Self::OrdersLibrary
            | Self::Dependent => true,
            Self::Villainous | Self::Stack { .. } => false,
        }
    }
}

/// The lowering of a loop whose visits are ordered. The result is `None` for
/// every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    visits: &Visits<'_>,
) -> Option<Lowered<()>> {
    if let Some(body) = orders_own_library(visits) {
        let visits = Visits {
            body: &body,
            ..*visits
        };
        return Some(run(lowering, scope, &visits, Whole::OrdersLibrary));
    }
    let whole = Whole::of(visits)?;
    let named = scope.batch_moves.keys().copied().collect::<BTreeSet<_>>();
    let lowered = run(lowering, scope, visits, whole);
    scope.batch_moves.retain(|result, _| named.contains(result));
    Some(lowered)
}

/// The whole body for each player in order, one visit after another.
fn run(
    lowering: &mut Lowering,
    scope: &mut Scope,
    visits: &Visits<'_>,
    whole: Whole<'_>,
) -> Lowered<()> {
    let Visits {
        instruction,
        domain,
        binding,
        start,
        body,
    } = *visits;
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("loop over players inside a loop over players"),
        ));
    }
    let mut visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let order = start.map(|start| {
        start.order(scope).ok_or_else(|| {
            let gap = "direction that this resolution did not choose";
            lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap))
        })
    });
    let mut order = order.transpose()?;
    // A test of the players is read once, before the first choice changes
    // anything (rule 608.2h).
    if !matches!(
        domain,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..) | ir::PlayerSet::OthersThan(..)
    ) {
        let Some(set) =
            receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
        else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
            ));
        };
        players::each_player_with_order(
            scope,
            visited,
            players::Timing::TurnOrder,
            order,
            |scope, item| {
                scope.emitter.push(Operation::Capture {
                    capture_tag: set,
                    value: item,
                });
            },
        );
        order = Some(receipt::load(scope, set, ValueType::PlayerSet));
        visited = players::Visited::gathered();
    }
    scope.visitor_saw = seen_by_visitor(body, binding);
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        order,
        |scope, item| {
            scope.loop_player = Some((binding, item));
            scope.whole_visit = true;
            // A move of a visit can then report its arrival to that visit.
            if whole.reports() {
                scope.emitter.set_pass_block(true);
            }
            let lowered = if let Whole::Stack { decider, act } = whole {
                stack_visit(lowering, scope, decider, act)
            } else {
                lowering.field("body", |lowering| lower_program(lowering, scope, body))
            };
            if whole.reports() {
                scope.emitter.set_pass_block(false);
            }
            scope.whole_visit = false;
            scope.loop_player = None;
            lowered
        },
    )
}

/// "Each player puts all cards revealed this way on the bottom of their
/// library" while they are in that library: the cards change no zone, so the
/// visit is an order of them that the player chooses (rules 400.7 and 401.4).
fn orders_own_library(visits: &Visits<'_>) -> Option<ir::Program> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    objects,
                    destination:
                        ir::MovementDestination::Library {
                            position:
                                position @ (ir::LibraryPosition::Top | ir::LibraryPosition::Bottom),
                            order: ir::MovementOrder::DestinationDefault,
                            arrival,
                        },
                    qualifiers,
                },
        },
    ] = visits.body.instructions.as_slice()
    else {
        return None;
    };
    if visits.start.is_some()
        || !qualifiers.is_empty()
        || !arrival.states.is_empty()
        || !arrival.counters.is_empty()
    {
        return None;
    }
    let player = ir::PlayerRef::Bound(ir::LoopBinding(visits.binding));
    let objects = joint_step::own_observed(visits.domain, visits.binding, objects)?;
    Some(ir::Program {
        instructions: vec![ir::Instruction::Effect {
            result: result.clone(),
            operation: ir::Operation::ReorderLibrary {
                chooser: player.clone(),
                library_owner: player,
                objects,
                end: if matches!(position, ir::LibraryPosition::Top) {
                    ir::SequenceEnd::Top
                } else {
                    ir::SequenceEnd::Bottom
                },
                order: ir::CardOrder::Chosen,
            },
        }],
    })
}

/// A cast asks its own question; a copy is offered first.
fn stack_visit(
    lowering: &mut Lowering,
    scope: &mut Scope,
    decider: Option<&ir::PlayerRef>,
    act: &ir::Program,
) -> Lowered<()> {
    let Some(decider) = decider else {
        return lowering.field("body", |lowering| lower_program(lowering, scope, act));
    };
    play_cards::lower_optional(lowering, scope, decider, act).unwrap_or_else(|| {
        lowering.field("body", |lowering| offered(lowering, scope, decider, act))
    })
}

/// The whole visit is a villainous choice of its player.
fn villainous(body: &ir::Program, binding: u32) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseAction {
                    actor: ir::PlayerSet::One(ir::PlayerRef::Bound(actor)),
                    villainous: true,
                    ..
                },
            ..
        }] if actor.0 == binding
    )
}

/// The whole visit is one spell or copy that its player puts onto the stack,
/// or may put there.
fn on_the_stack(
    binding: u32,
    body: &ir::Program,
) -> Option<(Option<&ir::PlayerRef>, &ir::Program)> {
    let [instruction] = body.instructions.as_slice() else {
        return None;
    };
    if let ir::Instruction::Optional { decider, body } = instruction {
        return (matches!(decider, ir::PlayerRef::Bound(player) if player.0 == binding)
            && matches!(
                body.instructions.as_slice(),
                [ir::Instruction::Effect {
                    operation: ir::Operation::PlayCards { .. } | ir::Operation::CopyOnStack { .. },
                    ..
                }]
            ))
        .then_some((Some(decider), body));
    }
    // "Each other player copies that spell": the copies are made for one
    // player after another, each with that player's new targets.
    matches!(
        instruction,
        ir::Instruction::Effect {
            operation:
                ir::Operation::CopyOnStack {
                    actor: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                    ..
                },
            ..
        } if player.0 == binding
    )
    .then_some((None, body))
}

/// The steps of a visit, also of one that its player may decline.
fn own_steps(body: &ir::Program, binding: u32) -> &[ir::Instruction] {
    if let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::Bound(decider),
            body: offer,
        },
    ] = body.instructions.as_slice()
        && decider.0 == binding
    {
        return &offer.instructions;
    }
    &body.instructions
}

/// The results of the steps that show cards to the visited player alone.
fn seen_by_visitor(body: &ir::Program, binding: u32) -> BTreeSet<u32> {
    own_steps(body, binding)
        .iter()
        .filter_map(|instruction| {
            let ir::Instruction::Effect { result, operation } = instruction else {
                return None;
            };
            let (ir::Operation::Search {
                searcher: viewer, ..
            }
            | ir::Operation::LookAt { player: viewer, .. }) = operation
            else {
                return None;
            };
            matches!(viewer, ir::PlayerRef::Bound(id) if id.0 == binding).then_some(result.0)
        })
        .collect()
}

/// The visit begins with a search of the player's own library, and the player
/// then chooses among the found cards.
fn chooses_among_found(body: &ir::Program, binding: u32) -> bool {
    let [
        ir::Instruction::Effect {
            result: found,
            operation:
                ir::Operation::Search {
                    searcher: ir::PlayerRef::Bound(searcher),
                    library_owner: ir::PlayerRef::Bound(owner),
                    ..
                },
        },
        rest @ ..,
    ] = own_steps(body, binding)
    else {
        return false;
    };
    searcher.0 == binding
        && owner.0 == binding
        && rest.iter().any(|instruction| {
            matches!(instruction, ir::Instruction::Effect {
                operation: ir::Operation::ChooseObjects {
                    player: ir::PlayerRef::Bound(chooser),
                    objects: ir::ObjectSet::Selected(among),
                    ..
                },
                ..
            } if chooser.0 == binding && among.0 == found.0)
        })
}

/// The visit begins with a private look at cards of the player's own library,
/// shows some of them, and puts all of them into that player's hand or back
/// into the library.
fn looks_and_shows(body: &ir::Program, binding: u32) -> bool {
    let bound =
        |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding);
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::LookAt { objects, player },
            ..
        },
        rest @ ..,
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let own_top = matches!(super::objects::prefix(objects), Ok((owner, _)) if bound(owner));
    bound(player)
        && own_top
        && rest.iter().all(|instruction| {
            let ir::Instruction::Effect { operation, .. } = instruction else {
                return false;
            };
            if let ir::Operation::ChooseObjects { player, .. }
            | ir::Operation::ReorderLibrary {
                library_owner: player,
                ..
            } = operation
            {
                return bound(player);
            }
            matches!(
                operation,
                ir::Operation::Reveal { .. }
                    | ir::Operation::Move {
                        destination: ir::MovementDestination::OwnersHand(_),
                        ..
                    }
            )
        })
}

/// The controller mills a card of their own in each visit, so each visit takes
/// the card that the visit before it left on top (rule 608.2f).
fn takes_a_shared_card(body: &ir::Program) -> bool {
    body.instructions.iter().any(|instruction| {
        matches!(
            instruction,
            ir::Instruction::Effect {
                operation: ir::Operation::Mill {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    ..
                },
                ..
            }
        )
    })
}

/// The visited player draws as many cards as they choose (rule 121.2c).
fn draws_up_to(body: &ir::Program, binding: u32) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::DrawUpTo {
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                ..
            },
            ..
        }] if player.0 == binding
    )
}

/// The visited player creates tokens, and counters go on those. Nobody
/// chooses between the visits, so no player sees one creation without the
/// others, and each visit reads the number of its own player.
fn counts_on_own_new_token(body: &ir::Program, binding: u32) -> bool {
    let [
        ir::Instruction::Effect {
            result: created,
            operation:
                ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                    ..
                },
        },
        ir::Instruction::Effect {
            operation: ir::Operation::PutCounters { placements },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    player.0 == binding
        && matches!(placements.as_slice(), [placement]
            if matches!(&placement.recipients,
                ir::Recipients::Objects(ir::ObjectSet::Created(set)) if set.0 == created.0))
}
