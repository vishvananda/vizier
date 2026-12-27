//! Players of a loop who each search their own library (rules 101.4, 608.2e
//! and 701.23). Each visit, in turn order, waits for that player's private
//! search and adds the found cards, and the player who searched, to what the
//! loop gathers. Each later instruction of the body is then one instruction
//! for all found cards or all searchers, so no card moves before the last
//! choice. A player who "may" search answers in the same visit.
//!
//! Work: one scan of each searching library in its visit, and one pass over
//! the found cards and the searchers for each later instruction.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_content_magic::bound_library_move::Destination;
use vizier_content_magic::bound_library_search::{ManaValueFilter, SearchFilter};
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, GATHERED_OBJECTS_CAPTURE,
    GATHERED_PLAYERS_CAPTURE, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind,
    QueryKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::flow::accepted_payment;
use super::{card_sets, flow, operation, players, receipt, search, values};

/// The search that begins each visit.
struct Search<'a> {
    result: u32,
    node: &'a ir::Operation,
    choice: &'a ir::SearchChoice,
}

/// An instruction that all searchers do after the last search.
enum After {
    Reveal,
    Hand,
    Battlefield {
        tapped: bool,
    },
    /// Each searcher shuffles. `around` leaves the found card out (rule
    /// 701.24c).
    Shuffle {
        around: bool,
    },
    /// Each searcher puts the found card on top.
    Top,
}

/// The lowering of a loop whose body begins with a search of the loop
/// player's own library. The result is `None` for every other body.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let (offered, steps) = match body.instructions.as_slice() {
        [
            ir::Instruction::Optional {
                decider: ir::PlayerRef::Bound(decider),
                body: offer,
            },
        ] if decider.0 == binding => (true, offer.instructions.as_slice()),
        steps => (false, steps),
    };
    let (first, rest) = steps.split_first()?;
    let search = own_search(first, binding)?;
    Some(searched(
        lowering,
        scope,
        instruction,
        domain,
        binding,
        offered,
        &search,
        rest,
    ))
}

fn own_search(instruction: &ir::Instruction, binding: u32) -> Option<Search<'_>> {
    let ir::Instruction::Effect {
        result,
        operation:
            node @ ir::Operation::Search {
                searcher: ir::PlayerRef::Bound(searcher),
                library_owner: ir::PlayerRef::Bound(owner),
                top: None,
                choices,
                also,
                either: false,
                outside: false,
            },
    } = instruction
    else {
        return None;
    };
    let [choice] = choices.as_slice() else {
        return None;
    };
    (searcher.0 == binding && owner.0 == binding && also.is_empty()).then_some(Search {
        result: result.0,
        node,
        choice,
    })
}

/// The action of one later instruction on the cards that the searches found,
/// or on the libraries of the searchers.
fn after(instruction: &ir::Instruction, binding: u32, result: u32) -> Option<After> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    let found =
        |objects: &ir::ObjectSet| matches!(objects, ir::ObjectSet::Selected(id) if id.0 == result);
    let loop_player =
        |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding);
    if let ir::Operation::Reveal { objects } = operation {
        return found(objects).then_some(After::Reveal);
    }
    if let ir::Operation::Shuffle {
        players: ir::PlayerSet::One(player),
        excluding,
    } = operation
    {
        let around = match excluding {
            None => false,
            Some(left) if found(left) => true,
            Some(_) => return None,
        };
        return loop_player(player).then_some(After::Shuffle { around });
    }
    if let ir::Operation::ReorderLibrary {
        chooser,
        library_owner,
        objects,
        end: ir::SequenceEnd::Top,
        order: ir::CardOrder::Chosen,
    } = operation
    {
        return (loop_player(chooser) && loop_player(library_owner) && found(objects))
            .then_some(After::Top);
    }
    let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !found(objects) || !qualifiers.is_empty() {
        return None;
    }
    if let ir::MovementDestination::OwnersHand(arrival) = destination {
        return (arrival.counters.is_empty() && arrival.states.is_empty()).then_some(After::Hand);
    }
    // A player who searches an own library owns the card, so entry under
    // that player's control is entry under the owner's.
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    let owners = match controller {
        ir::EntryController::Player(player) => loop_player(player),
        ir::EntryController::Owner => true,
    };
    (owners
        && arrival.controller.is_none()
        && arrival.counters.is_empty()
        && arrival.states.is_empty())
    .then_some(After::Battlefield {
        tapped: arrival.tapped,
    })
}

#[expect(
    clippy::too_many_arguments,
    reason = "the parts of one loop, which the recognizer above split"
)]
fn searched(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    offered: bool,
    search: &Search<'_>,
    rest: &[ir::Instruction],
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)))
    };
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.loop_player.is_some()
    {
        return refuse(lowering, "decision inside a player loop");
    }
    let sets = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet).zip(
        receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet),
    );
    let Some((found_set, searcher_set)) = sets else {
        return refuse(lowering, receipt::GATHERED_SETS_SPENT);
    };
    let mut actions = Vec::with_capacity(rest.len());
    let mut revealed = false;
    for step in rest {
        let Some(action) = after(step, binding, search.result) else {
            return refuse(lowering, "steps of one player inside a player loop");
        };
        revealed |= matches!(action, After::Reveal);
        // Rule 701.23b: a card with a quality is shown before it goes into
        // a hand.
        if matches!(action, After::Hand)
            && !revealed
            && !matches!(search.choice.filter, ir::ObjectFilter::Any)
        {
            return refuse(lowering, "unrevealed card of a searched quality");
        }
        // Cards of one player would need an order among them.
        if matches!(action, After::Top)
            && !matches!(
                search.choice.count,
                ir::Count::AsManyAsCan(ir::Expr::Constant(1))
                    | ir::Count::Exactly(ir::Expr::Constant(1))
            )
        {
            return refuse(lowering, "order of several cards of each searcher");
        }
        actions.push(action);
    }
    let (filter, amount) = quality(scope, search.choice).map_or_else(
        || {
            Err(lowering.refuse(
                "Operation",
                search.node,
                NodeCapability::Engine("library selection"),
            ))
        },
        Ok,
    )?;
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let shuffles = actions
        .iter()
        .any(|action| matches!(action, After::Shuffle { .. } | After::Top));
    let chosen_x = if filter
        .mana_value
        .as_ref()
        .is_some_and(ManaValueFilter::uses_chosen_x)
    {
        scope.announced_x()
    } else {
        None
    };
    // A visit can wait only in the outermost loop, and a loop over targets
    // nests one in another, so the targeted players are read first.
    let mut order = None;
    let mut visited = visited;
    if matches!(domain, ir::PlayerSet::Targets(_)) {
        let Some(tag) =
            receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
        else {
            return refuse(lowering, receipt::GATHERED_SETS_SPENT);
        };
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
            gather(scope, tag, item);
        });
        order = Some(receipt::load(scope, tag, ValueType::PlayerSet));
        visited = players::Visited::gathered();
    }
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        order,
        |scope, item| {
            let accepted = offered.then(|| accepted_payment::ask(scope, item));
            if accepted.is_some() {
                scope.emitter.open_block();
            }
            scope.loop_player = Some((binding, item));
            // The number is read before any card moves (rule 608.2h).
            let count = amount.map(|amount| {
                lowering.field("body", |lowering| {
                    values::nonnegative(lowering, scope, amount)
                })
            });
            scope.loop_player = None;
            let lowered = match count {
                Some(Ok(count)) => visit(scope, &filter, item, chosen_x, Some(count)),
                None => visit(scope, &filter, item, chosen_x, None),
                Some(Err(refusal)) => Err(Some(refusal)),
            };
            let found = lowered.map(|found| {
                gather(scope, found_set, found);
                if shuffles {
                    gather(scope, searcher_set, item);
                }
            });
            if let Some(accepted) = accepted {
                let operations = scope.emitter.close_block();
                scope
                    .emitter
                    .push(flow::conditional(accepted, false, operations, Vec::new()));
            }
            found
        },
    )
    .or_else(|refusal| match refusal {
        Some(refusal) => Err(refusal),
        None => refuse(lowering, "library selection"),
    })?;
    let found = receipt::load(scope, found_set, ValueType::ObjectSet);
    let searchers = shuffles.then(|| receipt::load(scope, searcher_set, ValueType::PlayerSet));
    for action in actions {
        match action {
            After::Reveal => {
                let viewers = scope.emitter.register(ValueType::PlayerSet);
                search::emit_reveal(scope, found, viewers);
            }
            After::Hand => {
                search::emit_move(scope, found, MAXIMUM_BOUNDED_ITEMS, Destination::OwnersHand);
            }
            After::Battlefield { tapped } => enter_under_owners(scope, found, tapped),
            After::Shuffle { around } => {
                shuffle(scope, searchers.unwrap_or(found), around.then_some(found));
            }
            After::Top => put_on_top(scope, searchers.unwrap_or(found), found),
        }
    }
    Ok(())
}

/// The filter of the search, and its number if the game gives it.
fn quality<'a>(
    scope: &Scope,
    choice: &'a ir::SearchChoice,
) -> Option<(SearchFilter, Option<&'a ir::Expr>)> {
    if !choice.constraints.is_empty() {
        return None;
    }
    let (maximum, required, amount) = search::quantity(choice)?;
    let mut filter = super::search_quality::bind(&choice.filter, maximum, true)?;
    filter.policy.require_count = required;
    let uses_x = filter
        .mana_value
        .as_ref()
        .is_some_and(ManaValueFilter::uses_chosen_x);
    (!uses_x || scope.variable_x).then_some((filter, amount))
}

/// The private search of one visit: the register of the found cards.
fn visit(
    scope: &mut Scope,
    filter: &SearchFilter,
    player: Register,
    chosen_x: Option<Register>,
    count: Option<Register>,
) -> Result<Register, Option<Refused>> {
    let found = scope.emitter.register(ValueType::ObjectSet);
    let first = scope.emitter.register(ValueType::Region).index;
    let mut operations = filter
        .prefix(player, player, found, first, chosen_x, count)
        .ok_or(None)?;
    for operation in &mut operations {
        if let Some(out) = vizier_rules::register_flow::defines(operation) {
            scope.emitter.reserve_through(out.index);
        }
        if let Operation::ApplyAction {
            kind: ActionKind::BindLibrarySelection,
            continuation_slot,
            ..
        } = operation
        {
            *continuation_slot = Some(scope.emitter.continuation());
        }
    }
    scope.emitter.capture(CaptureSpec {
        tag: SELECTED_OBJECTS_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    for capability in [
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::CoreAction(ActionKind::BindLibrarySelection),
    ] {
        scope.emitter.require(capability);
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    Ok(found)
}

fn gather(scope: &mut Scope, capture_tag: u16, value: Register) {
    scope
        .emitter
        .push(Operation::Capture { capture_tag, value });
}

/// All found cards enter at the same time, each under its owner's control.
fn enter_under_owners(scope: &mut Scope, cards: Register, tapped: bool) {
    let region = scope.emitter.register(ValueType::Region);
    let item = scope.emitter.register(ValueType::Object);
    let target = scope.emitter.register(ValueType::Target);
    let owner = scope.emitter.register(ValueType::Player);
    for capability in [
        Capability::RegionQuery,
        Capability::OwnerQuery,
        Capability::ZoneMoveProposal,
    ] {
        scope.emitter.require(capability);
    }
    let mut operations = vec![Operation::ResolveRegion {
        out: region,
        kind: RegionKind::Battlefield,
        owner: None,
    }];
    let mut inputs = vec![target, region, owner];
    if tapped {
        let arrival = scope.emitter.register(ValueType::Bool);
        operations.push(Operation::ConstBool {
            out: arrival,
            value: true,
        });
        inputs.push(arrival);
    }
    operations.push(Operation::ForEach {
        collection: cards,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: item,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![item],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
        ],
    });
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations,
    });
}

/// Each searcher shuffles, in turn order. `left` holds the found cards that
/// stay out of the shuffle.
fn shuffle(scope: &mut Scope, searchers: Register, left: Option<Register>) {
    each_searcher(scope, searchers, |scope, item| {
        let mut inputs = vec![item];
        if let Some(cards) = left {
            inputs.push(card_sets::in_zone(scope, RegionKind::Library, item, cards));
        }
        let maximum = if left.is_some() {
            1
        } else {
            MAXIMUM_BOUNDED_ITEMS
        };
        operation::apply(scope, ActionKind::ShuffleLibrary, inputs, maximum);
    });
}

/// Each searcher puts the own found card on top (rule 401.4).
fn put_on_top(scope: &mut Scope, searchers: Register, found: Register) {
    each_searcher(scope, searchers, |scope, item| {
        let cards = card_sets::in_zone(scope, RegionKind::Library, item, found);
        let bottom = card_sets::boolean(scope, false);
        let random = card_sets::boolean(scope, false);
        operation::apply(
            scope,
            ActionKind::ReorderLibraryObjects,
            vec![item, cards, bottom, random],
            MAXIMUM_BOUNDED_ITEMS,
        );
    });
}

fn each_searcher(scope: &mut Scope, searchers: Register, body: impl FnOnce(&mut Scope, Register)) {
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    body(scope, item);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: searchers,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}
