//! Owner of a player loop (rules 101.4 and 608.2f). For a body without a
//! decision, the ordinary operation lowering produces one player's part with
//! the loop player bound. The proposals it emits then decide how the parts
//! of all players combine. The engine cannot wait for a choice inside a loop,
//! so a choice of each player's own objects leaves the loop: see
//! `each_player_choice`. Another decision is refused.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{Visitor, Walk};
use vizier_rules::{
    ActionKind, GATHERED_PLAYERS_CAPTURE, HandLibraryTransfer, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register, ValueType,
};

use super::bindings::{Extent, Resolution, Scope};
use super::body::lower_program;
use super::context::{Lowered, Lowering, NodeCapability};
use super::hands::Transfer;
use super::ordered_visits::{Start, Visits};
use super::{operation, players, receipt};

/// What one player's part does, and which registers hold that player's own
/// players, regions and objects.
#[derive(Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is one independent fact about the part"
)]
struct Part {
    own: BTreeSet<u16>,
    moves: bool,
    life: bool,
    shuffles: bool,
    tokens: bool,
    /// Damage, which the source deals to all of its recipients at once.
    damage: bool,
    /// Game losses, which all matching players suffer at once (rule 104.3e).
    losses: bool,
    /// Continuous effects, one for each object of the part (rule 611.2c).
    effects: bool,
    /// The captures since the last effect: whether one is the part's own, and
    /// whether one is shared with the other parts.
    captured: (bool, bool),
    /// The part adds to a set that an instruction after the loop takes.
    gathers: bool,
    /// The body ends in a shuffle.
    separate_shuffle: bool,
    /// The shuffle taken out of the part, to follow the moves of all players.
    deferred_shuffle: Option<Operation>,
}

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Lowered<()> {
    // A loop over the friends or the foes gathers for one action.
    if let Some(lowered) = super::friend_or_foe::lower_loop(lowering, scope, instruction) {
        return lowered;
    }
    // A public choice in each visit, in the order that the loop names.
    if let Some(lowered) = super::each_player_choice::lower_ordered(lowering, scope, instruction) {
        return lowered;
    }
    // Each player in turn pays the mana they choose.
    if let Some(lowered) = super::join_forces::lower(lowering, scope, instruction) {
        return lowered;
    }
    // Each player in turn pays any amount of life.
    if let Some(lowered) = super::paid_amount::in_turn(lowering, scope, instruction) {
        return lowered;
    }
    if let Some(lowered) = stated_order(lowering, scope, instruction) {
        return lowered;
    }
    let ir::Instruction::ForEachPlayer {
        players: domain,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("player loop in a chosen order or direction"),
        ));
    };
    if let Some(batch) = super::tokens::copy::by_defender(lowering, scope, domain, binding.0, body)
    {
        return batch;
    }
    super::discard_share::entering(scope, instruction);
    // The engine has one batch action for every player's whole hand.
    if let Some(transfer) = super::hands::transfer(instruction) {
        match transfer {
            Transfer::DiscardAll => return whole_hands(lowering, scope, instruction, false),
            Transfer::ShuffleAllWithGraveyards => {
                return whole_hands(lowering, scope, instruction, true);
            }
            // These results are counted per player by a later draw.
            Transfer::ShuffleHands(_)
            | Transfer::ShuffleController(_)
            | Transfer::DiscardController(_) => {}
        }
    }
    // The engine discards the hands of any set of players at once.
    if !matches!(domain, ir::PlayerSet::All)
        && let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice()
        && super::hands::discards_own_hand(operation, binding.0)
    {
        return some_hands(lowering, scope, instruction, domain);
    }
    // Each player's count of their own cards is read in that player's visit.
    if let Some(lowered) =
        super::player_batch_exile::lower(lowering, scope, domain, binding.0, body)
    {
        return lowered;
    }
    if super::player_types::bind(lowering, scope, domain, binding.0, body) {
        return Ok(());
    }
    if let Some(lowered) = super::card_sets::reveal_each(lowering, scope, domain, binding.0, body) {
        return lowered;
    }
    // Each player chooses, and then one action takes all chosen objects.
    if let Some(lowered) =
        super::each_player_choice::lower(lowering, scope, domain, binding.0, body)
    {
        return lowered;
    }
    // Each visit ends before the next one starts.
    let visits = Visits {
        instruction,
        domain,
        binding: binding.0,
        start: None,
        body,
    };
    if let Some(lowered) = super::ordered_visits::lower(lowering, scope, &visits) {
        return lowered;
    }
    // Each player walks their own library, and then all cards move at once.
    if let Some(lowered) =
        super::loop_walks::lower(lowering, scope, instruction, (domain, binding.0), body)
    {
        return lowered;
    }
    // Each player flips a coin, and then all players of one side act.
    if let Some(lowered) =
        super::loop_flips::lower(lowering, scope, instruction, (domain, binding.0), body)
    {
        return lowered;
    }
    // The controller answers for each player, and then creates once.
    if let Some(lowered) =
        super::controller_offers::lower(lowering, scope, instruction, (domain, binding.0), body)
    {
        return lowered;
    }
    // Each player answers, and then those who accepted act.
    if let Some(lowered) =
        super::loop_offers::lower(lowering, scope, instruction, domain, binding.0, body)
    {
        return lowered;
    }
    // Each player searches, and then what they found moves.
    if let Some(lowered) =
        super::loop_search::lower(lowering, scope, instruction, domain, binding.0, body)
    {
        return lowered;
    }
    // Each player pays or chooses what to give up, and then it goes.
    if let Some(lowered) =
        super::loop_unless::lower(lowering, scope, instruction, domain, binding.0, body)
    {
        return lowered;
    }
    // Each owner chooses a library end for the targets they own.
    if let Some(lowered) =
        super::movement::lower_owner_positions(lowering, scope, domain, binding.0, body)
    {
        return lowered;
    }
    // Each target is kept or left, and then the kept ones move at once.
    if let Some(lowered) = super::target_offers::lower(lowering, scope, domain, binding.0, body) {
        return lowered;
    }
    // A move into a library lowers together with that player's shuffle.
    if let [
        ir::Instruction::Effect {
            operation: ir::Operation::Move { .. },
            ..
        },
        ir::Instruction::Effect {
            operation: ir::Operation::Shuffle { .. },
            ..
        },
    ] = body.instructions.as_slice()
    {
        return one_part_each(lowering, scope, instruction, domain, binding.0, body, true);
    }
    // "Shuffles ... into their library" is the move and the shuffle in one.
    if let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    destination:
                        ir::MovementDestination::Library {
                            position: ir::LibraryPosition::Shuffled,
                            ..
                        },
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    {
        one_part_each(lowering, scope, instruction, domain, binding.0, body, true)?;
        if scope.final_step {
            return Ok(());
        }
        note_own_cards(scope, instruction);
        return super::receipt::keep_moved(lowering, scope, domain, result.0);
    }
    // Each player gives up one of their own, as told of that player.
    if let Some(lowered) =
        super::operation::each_players_own(lowering, scope, domain, binding.0, body)
    {
        return lowered;
    }
    // An instruction about each player's own objects and about no number of
    // the player is one action of all players, so the body lowers as such.
    if !keeps_one_part_each(scope, body)
        && let Some(lowered) = super::joint_step::lower(lowering, scope, domain, binding.0, body)
    {
        return lowered;
    }
    // Each player changes their life and then gives up their own number.
    if let Some(lowered) =
        super::loop_gather::lower(lowering, scope, instruction, domain, binding.0, body)
    {
        return lowered;
    }
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        // The engine cannot wait for an answer inside a loop.
        let gap = if super::joint_step::holds_decision(body) {
            "decision inside a player loop"
        } else {
            "steps of one player inside a player loop"
        };
        return Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)));
    };
    if let ir::Operation::Together(operations) = operation
        && (matches!(
            domain,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        ) || operations
            .iter()
            .all(|one| matches!(one, ir::Operation::Sacrifice { .. })))
    {
        let visited = Some((domain, binding.0));
        return super::sacrifice_pair::lower(lowering, scope, operation, operations, visited);
    }
    // All damage from this instruction is dealt simultaneously, even
    // when it has a different amount for every player (120.4). The body's
    // owner reads each player's number, which can be relative to that
    // player. Every number is read before the first effect (rule 608.2h).
    let (players, timing) = if let ir::Operation::Draw { players, .. }
    | ir::Operation::GainLife { players, .. }
    | ir::Operation::LoseLife { players, .. } = operation
    {
        (players, players::Timing::TurnOrder)
    } else if let ir::Operation::DealDamage {
        source: ir::ObjectRef::Source,
        recipients: ir::Recipients::Players(players),
        additional,
        ..
    } = operation
        && additional.is_empty()
    {
        (players, players::Timing::Simultaneous)
    } else {
        return one_part_each(lowering, scope, instruction, domain, binding.0, body, false);
    };
    // "For each flip you win, draw a card": the controller draws in each
    // visit. Cards are drawn one at a time (rule 121.2), so no visit changes
    // what another one draws.
    let by_controller = matches!(
        (operation, players),
        (
            ir::Operation::Draw { .. },
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    );
    let by_visitor =
        matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding.0);
    if !(by_controller || by_visitor) || scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("effect of one visit on another player"),
        ));
    }
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    players::each_player(scope, visited, timing, |scope, item| {
        scope.loop_player = Some((binding.0, item));
        let lowered = lowering.field("body", |lowering| lower_program(lowering, scope, body));
        scope.loop_player = None;
        lowered
    })
}

/// A loop whose text states who is first, with whole visits in that order.
/// `None` is another loop, or one that starts with another player.
fn stated_order(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let (ir::Instruction::ForEachPlayer {
        players: domain,
        binding,
        starting_with: Some(first),
        in_chosen_direction: false,
        body,
    }
    | ir::Instruction::ForEachPlayerInTurnOrder {
        players: domain,
        binding,
        starting_with: Some(first),
        body,
    }) = instruction
    else {
        return None;
    };
    let visits = Visits {
        instruction,
        domain,
        binding: binding.0,
        start: Some(Start::of(first)?),
        body,
    };
    super::ordered_visits::lower(lowering, scope, &visits)
}

/// Note the moves of a lowered loop in which each visit takes objects that its
/// player owns. A library, a hand and a graveyard hold only such cards (rule
/// 400.3).
pub(super) fn note_own_cards(scope: &mut Scope, instruction: &ir::Instruction) {
    let ir::Instruction::ForEachPlayer { binding, body, .. } = instruction else {
        return;
    };
    for step in &body.instructions {
        let ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    objects,
                    destination,
                    ..
                },
        } = step
        else {
            continue;
        };
        let cards = if let ir::ObjectSet::Take { objects, .. } = objects {
            objects.as_ref()
        } else {
            objects
        };
        let own_cards = matches!(cards, ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Library | ir::EventZone::Hand | ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(id)),
            },
            ..
        } if id.0 == binding.0);
        let own_permanents =
            matches!(cards, ir::ObjectSet::Zone { filter, .. } if names_owner(filter, binding.0));
        if result.0 == u32::MAX || !(own_cards || own_permanents) {
            continue;
        }
        scope.own_card_moves.insert(result.0);
        if own_cards && matches!(destination, ir::MovementDestination::Library { .. }) {
            scope.cards_to_library.insert(result.0);
        }
    }
}

/// Whether each object that the filter admits is one that the visited player
/// owns.
fn names_owner(filter: &ir::ObjectFilter, binding: u32) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return parts.iter().any(|part| names_owner(part, binding));
    }
    matches!(
        filter,
        ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::Bound(id)))
            if id.0 == binding
    )
}

/// The player loops of a permission for exiled cards: the exile whose cards a
/// later permission names, and the permission of each player's own part.
/// `later` is what follows the loop. `None` is another loop.
pub(super) fn permitted_exile(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    later: &[ir::Instruction],
) -> Option<Lowered<usize>> {
    if scope.loop_player.is_some() {
        return None;
    }
    if let Some(result) = permits_own_part(scope, instruction) {
        return Some(grant_own_parts(lowering, scope, instruction, result).map(|()| 1));
    }
    let (mut moved, depth) = named_library_exile(instruction, later)?;
    let ir::Instruction::Effect { result, .. } = &mut moved else {
        return None;
    };
    // "This way" names no result, so the move has no number of its own yet.
    if result.0 == u32::MAX {
        result.0 = THIS_WAY;
    }
    let result = result.clone();
    // Each card of a player's library is that player's own.
    scope.own_card_moves.insert(result.0);
    if matches!(
        instruction,
        ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::All,
            ..
        }
    ) {
        scope.each_player_moves.insert(result.0);
    }
    scope.library_depth = Some(depth);
    let moved = ir::Program {
        instructions: vec![moved],
    };
    let lowered = lower_program(lowering, scope, &moved);
    scope.library_depth = None;
    // "The cards they exiled this way" of the next loop are those of this
    // one. That loop is lowered here, with the move named.
    let Some(next) = later.first().and_then(|next| named_this_way(next, &result)) else {
        return Some(lowered.map(|()| 1));
    };
    Some(lowered.and_then(|()| {
        let Some(named) = permits_own_part(scope, &next) else {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("cards exiled this way by another player loop"),
            ));
        };
        grant_own_parts(lowering, scope, &next, named).map(|()| 2)
    }))
}

/// The result number of a move that only "this way" names. The grammar
/// numbers the results from zero.
const THIS_WAY: u32 = u32::MAX - 1;

/// The loop of `instruction`, when it permits each player the cards that they
/// exiled "this way", with `result` as that exile.
fn named_this_way(instruction: &ir::Instruction, result: &ir::ResultId) -> Option<ir::Instruction> {
    let mut named = instruction.clone();
    let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::All,
        binding,
        body,
        ..
    } = &mut named
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect { changes, .. },
            ..
        },
    ] = body.instructions.as_mut_slice()
    else {
        return None;
    };
    let cards = changes.iter_mut().find_map(|change| {
        if let ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. }) = change {
            Some(cards)
        } else {
            None
        }
    })?;
    let set = super::play_grant::narrowed(cards).map_or(&*cards, |(set, ..)| set);
    let ir::ObjectSet::Earlier {
        what: ir::EarlierObjects::Exiled,
        by: Some(by),
    } = set
    else {
        return None;
    };
    if !matches!(by, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding.0) {
        return None;
    }
    *cards = ir::ObjectSet::MovedBy {
        result: result.clone(),
        phase: ir::ObjectPhase::After,
        player: ir::PlayerRef::Bound(ir::LoopBinding(binding.0)),
    };
    Some(named)
}

/// "Each opponent exiles the top two cards of their library" whose cards a
/// later instruction permits a player to play. The parts are one move of those cards of all the
/// libraries (rule 608.2f), so the move reports what arrived. Returns that
/// move and the number of cards of each library. `None` is another loop, or
/// a move whose cards no later instruction permits.
fn named_library_exile(
    instruction: &ir::Instruction,
    later: &[ir::Instruction],
) -> Option<(ir::Instruction, u16)> {
    let ir::Instruction::ForEachPlayer {
        players,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    if !matches!(
        players,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        return None;
    }
    let [ir::Instruction::Effect { result, operation }] = body.instructions.as_slice() else {
        return None;
    };
    let ir::Operation::Move {
        objects,
        destination:
            destination @ ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                ..
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    let Ok((ir::PlayerRef::Bound(owner), depth)) = super::objects::prefix(objects) else {
        return None;
    };
    let read = permits_result(later, result.0)
        || later
            .first()
            .is_some_and(|next| named_this_way(next, result).is_some());
    if owner.0 != binding.0 || !qualifiers.is_empty() || !read {
        return None;
    }
    let operation = ir::Operation::Move {
        objects: ir::ObjectSet::LibraryTops(players.clone()),
        destination: destination.clone(),
        qualifiers: Vec::new(),
    };
    let moved = ir::Instruction::Effect {
        result: result.clone(),
        operation,
    };
    Some((moved, depth))
}

/// "Each player may play the card they exiled this way": a loop whose whole
/// body permits the player of the pass to play their part of an earlier move
/// of all players. Each pass makes its own permission (rule 611.2c). Returns
/// the result of that move. `None` is another loop.
fn permits_own_part(scope: &Scope, instruction: &ir::Instruction) -> Option<u32> {
    let ir::Instruction::ForEachPlayer {
        players: ir::PlayerSet::All,
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation: ir::Operation::CreateContinuousEffect { changes, .. },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. }),
        prohibitions @ ..,
    ] = changes.as_slice()
    else {
        return None;
    };
    if !prohibitions
        .iter()
        .all(|change| matches!(change, ir::Change::PlayerRule(ir::PlayerRule::Prohibit(_))))
    {
        return None;
    }
    // "The card they exiled this way" can add that the card is still there.
    let cards = super::play_grant::narrowed(cards).map_or(cards, |(set, ..)| set);
    let ir::ObjectSet::MovedBy {
        result,
        phase: ir::ObjectPhase::After,
        player: ir::PlayerRef::Bound(member),
    } = cards
    else {
        return None;
    };
    (member.0 == binding.0 && scope.each_player_moves.contains(&result.0)).then_some(result.0)
}

/// "Can't play cards from their hand" is a prohibited cast and a prohibited
/// land play, each a rule of its own.
fn by_action(change: &ir::Change) -> Vec<ir::Change> {
    let ir::Change::PlayerRule(ir::PlayerRule::Prohibit(ir::PlayerAction::PlayCard(
        ir::ObjectFilter::InZone(zone),
    ))) = change
    else {
        return vec![change.clone()];
    };
    let from = Some(zone.clone());
    let filter = ir::ObjectFilter::Any;
    [
        ir::PlayerAction::CastSpell {
            from: from.clone(),
            filter: filter.clone(),
        },
        ir::PlayerAction::PlayLand { from, filter },
    ]
    .into_iter()
    .map(|action| ir::Change::PlayerRule(ir::PlayerRule::Prohibit(action)))
    .gather()
}

/// The loop of [`permits_own_part`]. The move reports its arrivals before the
/// loop, so every pass reads the same set.
fn grant_own_parts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    result: u32,
) -> Lowered<()> {
    let ir::Instruction::ForEachPlayer {
        players: domain,
        binding,
        body,
        ..
    } = instruction
    else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("steps of one player inside a player loop"),
        ));
    };
    let Some(arrived) = super::move_results::exiled_arrivals(scope, result) else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("move arrivals of a batch that no step can report"),
        ));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    // "And they can't ..." is said of every player, so it is one rule of all
    // of them, made once.
    let mut own = body.clone();
    let mut shared = None;
    if let [
        ir::Instruction::Effect {
            result: made,
            operation,
        },
    ] = body.instructions.as_slice()
        && let ir::Operation::CreateContinuousEffect {
            source,
            changes,
            duration,
            evaluation,
            ..
        } = operation
        && let [permission, prohibitions @ ..] = changes.as_slice()
        && !prohibitions.is_empty()
    {
        if let [
            ir::Instruction::Effect {
                operation: ir::Operation::CreateContinuousEffect { changes, .. },
                ..
            },
        ] = own.instructions.as_mut_slice()
        {
            *changes = vec![permission.clone()];
        }
        shared = Some(ir::Program {
            instructions: vec![ir::Instruction::Effect {
                result: made.clone(),
                operation: ir::Operation::CreateContinuousEffect {
                    source: source.clone(),
                    affected: ir::EffectSubjects::Players(ir::PlayerSet::All),
                    changes: prohibitions.iter().flat_map(by_action).gather(),
                    duration: duration.clone(),
                    evaluation: evaluation.clone(),
                },
            }],
        });
    }
    let body = &own;
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding.0, item));
        scope.own_arrivals = Some(arrived);
        let lowered = lowering.field("body", |lowering| lower_program(lowering, scope, body));
        scope.loop_player = None;
        scope.own_arrivals = None;
        lowered
    })?;
    match shared {
        Some(shared) => lower_program(lowering, scope, &shared),
        None => Ok(()),
    }
}

/// Whether an effect permits cards that `result` moved. One walk over the
/// instructions. Another reader of those cards has its own path.
fn permits_result(instructions: &[ir::Instruction], result: u32) -> bool {
    struct Permits(u32, bool);
    impl Visitor for Permits {
        fn operation(&mut self, operation: &ir::Operation) -> bool {
            if let ir::Operation::CreateContinuousEffect { changes, .. } = operation {
                self.1 |= changes.iter().any(|change| {
                    let ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. }) =
                        change
                    else {
                        return false;
                    };
                    let cards =
                        super::play_grant::narrowed(cards).map_or(cards, |(set, ..)| set);
                    super::play_grant::moved_by(cards) == Some(self.0)
                        || matches!(cards, ir::ObjectSet::MovedBy { result, .. } if result.0 == self.0)
                });
            }
            !self.1
        }
    }
    let mut permits = Permits(result, false);
    for instruction in instructions {
        instruction.walk(&mut permits);
    }
    permits.1
}

/// The bodies that lower one player's part at a time: each player has an own
/// number, or the parts form the one batch of the whole program.
fn keeps_one_part_each(scope: &Scope, body: &ir::Program) -> bool {
    let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
        return false;
    };
    matches!(
        operation,
        ir::Operation::Draw { .. }
            | ir::Operation::GainLife { .. }
            | ir::Operation::LoseLife { .. }
            | ir::Operation::DealDamage {
                source: ir::ObjectRef::Source,
                ..
            }
    ) || alone(scope)
        && matches!(
            operation,
            ir::Operation::Move { .. } | ir::Operation::Mill { .. } | ir::Operation::Shuffle { .. }
        )
        // Cards that enter "under their control" enter under their owners'.
        && !matches!(
            operation,
            ir::Operation::Move {
                destination: ir::MovementDestination::Battlefield {
                    controller: ir::EntryController::Player(_),
                    ..
                },
                ..
            }
        )
}

/// Whether a batch of several players can stand among other effects. The
/// instruction evaluator commits it at its own instruction
/// (`choice_prefix::batch_among_effects`). It runs the programs of spells and
/// abilities, and each mode of a modal one.
pub(super) fn batches_among_effects(scope: &Scope) -> bool {
    scope.spell_mode
        || scope.triggered_mode
        || matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
}

/// A batch of the whole instruction is the last effect of its program: what
/// an earlier instruction did is committed before the batch selects.
pub(super) fn last(scope: &Scope) -> bool {
    scope.final_step
        && matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
}

/// A batch of the whole instruction is the only effect of its program.
pub(super) fn alone(scope: &Scope) -> bool {
    scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && matches!(
            scope.resolution,
            Resolution::Spell | Resolution::Activated | Resolution::Triggered
        )
}

/// Every player discards a whole hand, or shuffles the hand and graveyard
/// into the library. All cards move as one event (rules 101.4 and 603.10a).
/// Other instructions may surround it (rule 608.2c).
fn whole_hands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    shuffle: bool,
) -> Lowered<()> {
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("loop over players inside a loop over players"),
        ));
    }
    let set = players::turn_order(scope);
    if !shuffle {
        super::discard_share::hands(scope, set);
        operation::apply(
            scope,
            ActionKind::DiscardHands,
            vec![set],
            MAXIMUM_BOUNDED_ITEMS,
        );
        return Ok(());
    }
    shuffle_hands_and_graveyards(scope, set);
    Ok(())
}

/// The players shuffle their hand and graveyard into their library. All cards
/// move as one event, and then each player shuffles in turn order (rule
/// 101.4).
pub(super) fn shuffle_hands_and_graveyards(scope: &mut Scope, set: Register) {
    let mode = scope
        .emitter
        .constant(i64::from(HandLibraryTransfer::HandAndGraveyard.tag()));
    operation::apply(
        scope,
        ActionKind::MoveHandsToLibraries,
        vec![set, mode],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let item = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    operation::apply(
        scope,
        ActionKind::ShuffleLibrary,
        vec![item],
        MAXIMUM_BOUNDED_ITEMS,
    );
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: set,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}

/// Each player of a set discards a whole hand, all cards as one event (rule
/// 101.4). The loop only collects the players.
///
/// Work: one visit of each player and then one action.
fn some_hands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
) -> Lowered<()> {
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("discard of the hands of a selected set of players"),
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
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.emitter.push(Operation::Capture {
            capture_tag: set,
            value: item,
        });
    });
    let players = receipt::load(scope, set, ValueType::PlayerSet);
    super::discard_share::hands(scope, players);
    operation::apply(
        scope,
        ActionKind::DiscardHands,
        vec![players],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// Lower one player's part with the ordinary operation lowering. Moves of
/// all players form one batch (rule 603.10a). Among other effects, so do the
/// life changes and the token creations of all players (rule 608.2f). Alone
/// they are the whole program, which commits at once. Shuffles follow turn
/// order, and the shuffles of a body follow the moves of all players (rule
/// 608.2e). Work is linear in the emitted operations here and in players,
/// moved cards and created tokens when the program runs.
fn one_part_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
    separate_shuffle: bool,
) -> Lowered<()> {
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("loop over players inside a loop over players"),
        ));
    }
    let among = !alone(scope);
    let within = NodeCapability::Engine("one batch of several players within a sequence");
    if among && !batches_among_effects(scope) {
        return Err(lowering.refuse("Instruction", instruction, within));
    }
    // Each proposal of attackers replaces the same combat record.
    if among
        && matches!(
            body.instructions.as_slice(),
            [ir::Instruction::Effect {
                operation: ir::Operation::CreateTokens { entry, .. },
                ..
            }] if entry
                .states
                .iter()
                .any(|state| matches!(state, ir::BattlefieldState::Attacking { .. }))
        )
    {
        let gap = NodeCapability::Engine("several creations of attacking tokens in one event");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    // A later shuffle reads the set of players again. A body that only
    // creates tokens or sets life totals reads it once, so it takes every
    // set that names its members by a test.
    let once = matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::CreateTokens { .. }
                | ir::Operation::CreateContinuousEffect { .. }
                | ir::Operation::SetLifeTotal { .. }
                | ir::Operation::Keyword {
                    action: ir::KeywordAction::LoseGame,
                    ..
                },
            ..
        }]
    );
    let rereadable = matches!(
        domain,
        ir::PlayerSet::All | ir::PlayerSet::OpponentsOf(..) | ir::PlayerSet::OthersThan(..)
    ) || once
        && matches!(
            domain,
            ir::PlayerSet::Matching { .. } | ir::PlayerSet::Intersection(..)
        );
    let selected = NodeCapability::Engine("one batch over a selected set of players");
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    let mut part = Part {
        separate_shuffle,
        ..Part::default()
    };
    scope.emitter.open_block();
    let lowered =
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
            part.own.insert(item.index);
            scope.loop_player = Some((binding, item));
            let lowered = lowering.field("body", |lowering| lower_program(lowering, scope, body));
            scope.loop_player = None;
            lowered
        });
    let emitted = scope.emitter.close_block();
    lowered?;
    let mut operations = match combine(emitted, &mut part) {
        Ok(operations) => operations,
        Err(gap) => {
            return Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)));
        }
    };
    if part.captured.1 {
        let gap = NodeCapability::Engine("effect of one visit on a shared object");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    // Damage of all parts is one event, also when it is the whole program
    // (rule 608.2f). Every amount is read before it (rule 608.2h).
    // Damage and directed game loss are each one simultaneous event across
    // all affected players (rules 104.3e, 104.4b, and 608.2f). Directed game
    // loss is contracted for trigger resolution alone.
    if part.damage || part.losses {
        let wrong_shape = (part.damage && part.losses)
            || part.moves
            || part.life
            || part.shuffles
            || part.tokens
            || part.effects;
        let gap = if wrong_shape {
            "one batch of different effects over several players"
        } else if part.losses && scope.resolution != Resolution::Triggered && !scope.triggered_mode
        {
            "one batch of this action over several players"
        } else {
            ""
        };
        if !gap.is_empty() {
            return Err(lowering.refuse("Instruction", instruction, NodeCapability::Engine(gap)));
        }
        let each = operations.pop().into_iter().gather();
        operations.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: each,
        });
        for operation in operations {
            scope.emitter.push(operation);
        }
        return Ok(());
    }
    // Any other selection is read once, so the whole part must be one
    // batch that no later instruction of this body follows.
    let batched = matches!(
        (
            part.moves,
            part.life,
            part.shuffles,
            part.tokens,
            part.effects
        ),
        (true, false, false, false, false)
            | (false, true, false, false, false)
            | (false, false, false, true, false)
    );
    if !(rereadable || batched && part.deferred_shuffle.is_none()) {
        return Err(lowering.refuse("PlayerSet", domain, selected));
    }
    match (
        part.moves,
        part.life,
        part.shuffles,
        part.tokens,
        part.effects,
    ) {
        (false, true, false, false, false)
        | (false, false, true, false, false)
        | (false, false, false, true, false)
            if !among => {}
        // Each player has effects of their own. No player can see the order
        // in which one instruction makes them.
        (false, false, false, false, true) => {}
        (true, false, false, false, false)
        | (false, true, false, false, false)
        | (false, false, false, true, false) => {
            // `each_player` ends with the loop over the players.
            let each = operations.pop().into_iter().gather();
            operations.push(Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: each,
            });
        }
        // The visits change nothing.
        (false, false, false, false, false) if part.gathers => {}
        (false, false, true, false, false) => {
            return Err(lowering.refuse("Instruction", instruction, within));
        }
        _ => {
            return Err(lowering.refuse(
                "Instruction",
                instruction,
                NodeCapability::Engine("one batch of different effects over several players"),
            ));
        }
    }
    for operation in operations {
        scope.emitter.push(operation);
    }
    if let Some(shuffle) = &part.deferred_shuffle {
        // The record of the move keeps the moves alone.
        super::performed::leave_out(scope, shuffle);
        // Each player shuffles, also one who moved no card (rule 701.24c).
        let visited = lowering.field("players", |lowering| {
            players::visited_players(lowering, scope, domain)
        })?;
        players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
            operation::apply(
                scope,
                ActionKind::ShuffleLibrary,
                vec![item],
                MAXIMUM_BOUNDED_ITEMS,
            );
        });
    }
    Ok(())
}

/// Record the effects of one player's part. Each effect must act on a
/// player or an object that the part reached through the loop player, or all
/// players would act on the same thing. Inner batches join the outer one.
fn combine(operations: Vec<Operation>, part: &mut Part) -> Result<Vec<Operation>, &'static str> {
    let mut combined = Vec::with_capacity(operations.len());
    for mut operation in operations {
        match &mut operation {
            Operation::Simultaneous { operations, .. } => {
                combined.extend(combine(std::mem::take(operations), part)?);
                continue;
            }
            Operation::ForEach {
                collection,
                item,
                operations,
                ..
            } => {
                derive(part, &[*collection], *item);
                *operations = combine(std::mem::take(operations), part)?;
            }
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                *then_operations = combine(std::mem::take(then_operations), part)?;
                *else_operations = combine(std::mem::take(else_operations), part)?;
            }
            Operation::ResolveRegion { out, owner, .. } => {
                derive(part, owner.as_slice(), *out);
            }
            Operation::Select { out, inputs, .. } | Operation::Query { out, inputs, .. } => {
                derive(part, inputs, *out);
            }
            Operation::SelectMatching {
                out,
                objects,
                inputs,
                ..
            }
            | Operation::SelectEntering {
                out,
                objects,
                inputs,
                ..
            } => {
                derive(part, &[*objects], *out);
                derive(part, inputs, *out);
            }
            Operation::AsTarget { out, input } | Operation::AsObjectSet { out, input } => {
                derive(part, &[*input], *out);
            }
            Operation::ProposeEvent { kind, inputs } => {
                match kind {
                    ProposalKind::ZoneMove => part.moves = true,
                    ProposalKind::LifeChange => part.life = true,
                    // The second operand names the player who creates, and
                    // the fifth of six a stated defender. A creation that
                    // attacks the visited player is the visit's own, also
                    // when you create each one (rule 508.4).
                    ProposalKind::CreateToken => {
                        part.tokens = true;
                        let attacks_own = inputs.len() == 6
                            && require_own(part, inputs.get(4..).unwrap_or_default()).is_ok();
                        if !attacks_own {
                            require_own(part, inputs.get(1..).unwrap_or_default())?;
                        }
                        combined.push(operation);
                        continue;
                    }
                    // Also a copy names its creator third. Players may
                    // copy the same object (rule 707.2).
                    ProposalKind::CreateTokenCopy => {
                        part.tokens = true;
                        require_own(part, inputs.get(2..).unwrap_or_default())?;
                        combined.push(operation);
                        continue;
                    }
                    ProposalKind::Damage => part.damage = true,
                    ProposalKind::Discard => {
                        return Err("chosen discards of several players in one body");
                    }
                    ProposalKind::Draw
                    | ProposalKind::CounterChange
                    | ProposalKind::TapState
                    | ProposalKind::Reveal
                    | ProposalKind::RecordChosenValue
                    | ProposalKind::DestroyObjects => {
                        return Err("one batch of this effect over several players");
                    }
                }
                require_own(part, inputs)?;
            }
            // The captures name the objects and values of the next effect.
            // "That player can't attack you" is one effect for each player,
            // so what it names must be this player's own in one part only.
            Operation::Capture { capture_tag, value } => {
                let own = require_own(part, std::slice::from_ref(value));
                if vizier_rules::choice_prefix::gathered_capture(*capture_tag) {
                    own?;
                    part.gathers = true;
                } else {
                    part.captured.0 |= own.is_ok();
                    part.captured.1 |= own.is_err();
                    part.effects = true;
                }
            }
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                ..
            } => {
                let (own, shared) = std::mem::take(&mut part.captured);
                if shared && !own {
                    return Err("effect of one visit on a shared object");
                }
                part.effects = true;
            }
            // A skip waits for its own player's next turn part (CR
            // 614.10a). No player can see the order of these records.
            Operation::ApplyAction {
                kind: ActionKind::SkipTurnPart,
                inputs,
                ..
            } => {
                require_own(part, inputs)?;
                part.effects = true;
            }
            Operation::ApplyAction { kind, inputs, .. } => {
                if *kind == ActionKind::LoseGame {
                    require_own(part, inputs)?;
                    part.losses = true;
                    combined.push(operation);
                    continue;
                }
                if *kind != ActionKind::ShuffleLibrary {
                    return Err("one batch of this action over several players");
                }
                require_own(part, inputs)?;
                if part.separate_shuffle && part.moves {
                    part.deferred_shuffle = Some(operation);
                    continue;
                }
                part.shuffles = true;
            }
            Operation::Choose { .. }
            | Operation::PayCost { .. }
            | Operation::ChooseOutsideCard { .. } => {
                return Err("decision inside a player loop");
            }
            Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::CountMoves { .. }
            | Operation::AggregateObjects { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CheckedMultiply { .. } => {}
            Operation::CalculateCost { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::EmitContribution { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. }
            | Operation::Return
            | Operation::Fail { .. } => {
                return Err("one batch of this operation over several players");
            }
        }
        combined.push(operation);
    }
    Ok(combined)
}

/// A count or a test says nothing about whose objects a value holds.
fn derive(part: &mut Part, inputs: &[Register], out: Register) {
    if inputs.iter().any(|input| {
        input.value_type != ValueType::Int
            && input.value_type != ValueType::Bool
            && part.own.contains(&input.index)
    }) {
        part.own.insert(out.index);
    }
}

/// The first of these operands names what the effect acts on.
fn require_own(part: &Part, inputs: &[Register]) -> Result<(), &'static str> {
    if inputs
        .first()
        .is_some_and(|input| part.own.contains(&input.index))
    {
        Ok(())
    } else {
        Err("effect of one visit on a shared object")
    }
}
