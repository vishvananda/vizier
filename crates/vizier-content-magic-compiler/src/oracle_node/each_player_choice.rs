//! The players of a loop who each choose objects of their own, for one action
//! on all chosen objects together (rules 101.4, 101.4a and 608.2e).
//!
//! The choice is one `PlayersObjectSelection` action over the candidates of
//! all players. Each later instruction is lowered once, on the joint set. A
//! later `Selected` reads the chosen objects and a later `Unselected` reads
//! the other candidates. A later loop over the same players can read them too.
//! "All other" permanents are those of a printed set that no player chose.
//!
//! Work: one scan of the chosen zone of all players and one test for each
//! object. The action and each later instruction pass once over their sets.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::SubType;
use oracle_ir_grammar::model::visit::{Visitor, Walk as _};
use std::borrow::Cow;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ChoosingPlayers, GATHERED_OBJECTS_CAPTURE,
    GATHERED_PLAYERS_CAPTURE, IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, ProposalKind, QueryKind, RegionKind, Register, SELECTED_OBJECTS_CAPTURE,
    SelectorKind, TESTED_CHOICE, UNSELECTED_OBJECTS_CAPTURE, ValueType,
};

use super::bindings::{JointChoice, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::ordered_visits::Start;
use super::{
    card_choice, each_player_tested, filter, movement, objects, operation, players, receipt,
};

/// A loop body that starts with a choice by the loop player.
struct Choice<'a> {
    result: &'a ir::ResultId,
    operation: &'a ir::Operation,
    objects: &'a ir::ObjectSet,
    count: &'a ir::Count,
    constraints: &'a [ir::SelectionConstraint],
    /// The player may choose nothing.
    may: bool,
    /// The later instructions, and whether the player's "may" covers each.
    actions: Vec<(&'a ir::Instruction, bool)>,
}

/// Lower a loop that starts with a choice by its player, or that acts on the
/// choices of an earlier one. `None` is another loop.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if let Some(lowered) =
        super::operation::keep_in_each_visit(lowering, scope, domain, binding, body)
    {
        return Some(lowered);
    }
    if let Some(pick) = controller_pick(binding, body) {
        return Some(lower_picks(lowering, scope, domain, binding, &pick));
    }
    if let Some(choice) = first_choice(binding, body) {
        return Some(lower_choice(lowering, scope, domain, binding, &choice));
    }
    let choice = read_choice(scope, body)?;
    Some(lower_consumer(
        lowering, scope, domain, binding, &choice, body,
    ))
}

/// The body of a loop that starts with a choice by its player.
fn first_choice(binding: u32, program: &ir::Program) -> Option<Choice<'_>> {
    let (first, rest) = program.instructions.split_first()?;
    let (first, covered, may) = if let ir::Instruction::Optional {
        decider: ir::PlayerRef::Bound(decider),
        body,
    } = first
        && decider.0 == binding
    {
        let (first, covered) = body.instructions.split_first()?;
        (first, covered, true)
    } else {
        (first, &[][..], false)
    };
    let ir::Instruction::Effect {
        result,
        operation:
            operation @ ir::Operation::ChooseObjects {
                player: ir::PlayerRef::Bound(chooser),
                objects,
                count,
                constraints,
            },
    } = first
    else {
        return None;
    };
    (chooser.0 == binding).then(|| Choice {
        result,
        operation,
        objects,
        count,
        constraints,
        may,
        actions: covered
            .iter()
            .map(|instruction| (instruction, true))
            .chain(rest.iter().map(|instruction| (instruction, false)))
            .gather(),
    })
}

/// A loop in turn order from the controller whose visit is one public choice
/// of objects, by the controller or by the visited player. Each choice is
/// made in its visit, so a later player knows the earlier ones (rule 101.4).
/// `None` is another loop.
pub(super) fn lower_ordered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    let (domain, binding, pick) = ordered_pick(instruction)?;
    Some(lower_picks(lowering, scope, domain, binding, &pick))
}

/// Such a loop together with the next one, in which each player gains control
/// of the permanent they chose. All control effects start at the same time
/// (ruling of Order of Succession), so they are one action after the last
/// choice. The answer is the number of lowered instructions.
pub(super) fn lower_passed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instructions: &[ir::Instruction],
) -> Option<Lowered<usize>> {
    let [
        choice,
        ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::All,
            binding: taker,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
        ..,
    ] = instructions
    else {
        return None;
    };
    let (domain, binding, mut pick) = ordered_pick(choice)?;
    // Each player chooses among the permanents of another one, so no
    // permanent is chosen twice.
    if !matches!(pick.chooser, Chooser::VisitedPlayer)
        || pick.maximum != 1
        || !pick.kinds.is_empty()
        || !matches!(domain, ir::PlayerSet::All)
        || !of_next_player(&pick.objects, binding)
        || !passes_control(&body.instructions, taker.0, pick.result)
    {
        return None;
    }
    pick.passes = true;
    Some(lower_picks(lowering, scope, domain, binding, &pick).map(|()| 2))
}

/// Whether the filter names permanents that the next player in the chosen
/// direction controls.
fn of_next_player(objects: &ir::ObjectSet, binding: u32) -> bool {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
        ..
    } = objects
    else {
        return false;
    };
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    parts.iter().any(|part| {
        matches!(part, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
            ir::PlayerRef::InChosenDirection { from: Some(from), among: None },
        )) if matches!(from.as_ref(), ir::PlayerRef::Bound(id) if id.0 == binding))
    })
}

/// The choice of each visit of such a loop, with its players and its binding.
fn ordered_pick(instruction: &ir::Instruction) -> Option<(&ir::PlayerSet, u32, Pick<'_>)> {
    let ir::Instruction::ForEachPlayer {
        players: domain,
        binding,
        starting_with: Some(first),
        in_chosen_direction,
        body,
    } = instruction
    else {
        return None;
    };
    let start = if *in_chosen_direction {
        matches!(first, ir::PlayerRef::AbilityController).then_some(Start::InChosenDirection)?
    } else {
        Start::of(first)?
    };
    let [visit] = body.instructions.as_slice() else {
        return None;
    };
    let (visit, may) = if let ir::Instruction::Optional {
        decider: ir::PlayerRef::Bound(decider),
        body,
    } = visit
    {
        let [inner] = body.instructions.as_slice() else {
            return None;
        };
        ((decider.0 == binding.0).then_some(inner)?, true)
    } else {
        (visit, false)
    };
    let ir::Instruction::Effect { result, operation } = visit else {
        return None;
    };
    let VisitChoice {
        chooser,
        objects,
        minimum,
        maximum,
        constraints,
    } = visit_choice(operation, binding.0, may)?;
    // "A different card" leaves out what an earlier visit chose. "An
    // artifact, a creature, and a land" is one choice for each kind.
    let unchosen = matches!(constraints, [ir::SelectionConstraint::Unpicked]);
    let kinds = if unchosen {
        &[]
    } else {
        one_per_kind(constraints, maximum)?
    };
    let pick = Pick {
        result: result.0,
        objects,
        may: minimum == 0,
        maximum: if kinds.is_empty() { maximum } else { 1 },
        chooser,
        start: Some(start),
        unchosen,
        kinds,
        reveal: None,
        passes: false,
        after: &[],
    };
    Some((domain, binding.0, pick))
}

/// The choice of one visit of an ordered loop.
struct VisitChoice<'a> {
    chooser: Chooser,
    objects: Cow<'a, ir::ObjectSet>,
    minimum: u16,
    maximum: u16,
    constraints: &'a [ir::SelectionConstraint],
}

/// "Chooses a creature" and "chooses a creature card in your graveyard that
/// hasn't been chosen" are choices of objects by the visited player or by the
/// controller. `None` is another operation.
fn visit_choice(operation: &ir::Operation, binding: u32, may: bool) -> Option<VisitChoice<'_>> {
    let visited =
        |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding);
    if let ir::Operation::ChooseObjects {
        player,
        objects,
        count,
        constraints,
    } = operation
    {
        let chooser = if visited(player) {
            Chooser::VisitedPlayer
        } else if matches!(player, ir::PlayerRef::AbilityController) {
            Chooser::Controller
        } else {
            return None;
        };
        let (minimum, maximum) = bounds(count, may)?;
        return Some(VisitChoice {
            chooser,
            objects: Cow::Borrowed(objects),
            minimum,
            maximum,
            constraints,
        });
    }
    let ir::Operation::ChooseValue {
        choosers: ir::PlayerSet::One(chooser),
        kind: ir::ValueKind::Object,
        terms,
    } = operation
    else {
        return None;
    };
    let [ir::Operand::Filter(filter)] = terms.options.as_slice() else {
        return None;
    };
    if may
        || !visited(chooser)
        || !terms.exactly_one()
        || !terms.except.is_empty()
        || !terms.unchosen
        || terms.secret
        || terms.random
        || terms.ordered
    {
        return None;
    }
    Some(VisitChoice {
        chooser: Chooser::VisitedPlayer,
        objects: Cow::Owned(own_graveyard_cards(filter)?),
        minimum: 1,
        maximum: 1,
        constraints: &[ir::SelectionConstraint::Unpicked],
    })
}

/// The cards of the controller's graveyard that a filter of one kind of value
/// names, with its zone among its parts.
fn own_graveyard_cards(filter: &ir::ObjectFilter) -> Option<ir::ObjectSet> {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    let own_graveyard = |named: &ir::ZoneScope| {
        matches!(
            named,
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            }
        )
    };
    let (zones, rest): (Vec<_>, Vec<_>) = parts
        .iter()
        .partition(|part| matches!(part, ir::ObjectFilter::InZone(named) if own_graveyard(named)));
    let filter = match rest.as_slice() {
        [only] => (*only).clone(),
        several => ir::ObjectFilter::AllOf(several.iter().copied().cloned().gather()),
    };
    (zones.len() == 1).then_some(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players {
            zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        },
        kind: ir::ObjectKind::Card,
        filter,
    })
}

/// Who chooses in a visit.
#[derive(Clone, Copy)]
enum Chooser {
    VisitedPlayer,
    Controller,
}

/// The body of a loop in which each visit chooses objects for one player.
struct Pick<'a> {
    result: u32,
    objects: Cow<'a, ir::ObjectSet>,
    /// The chooser may choose nothing.
    may: bool,
    maximum: u16,
    chooser: Chooser,
    /// Who the visits start with. Without it they are in turn order from the
    /// active player.
    start: Option<Start>,
    /// Each choice leaves out what an earlier one took.
    unchosen: bool,
    /// One choice for each of these kinds; empty is one choice of any.
    kinds: &'a [ir::ObjectFilter],
    /// Each player first reveals their hand.
    reveal: Option<&'a ir::Instruction>,
    /// Each visited player gains control of the permanent chosen for them.
    passes: bool,
    /// The instructions on the chosen objects of all players.
    after: &'a [ir::Instruction],
}

/// A visit in which the controller chooses one object for the visited
/// player. All choices come first, in turn order, and then each later
/// instruction is one action for all players (rule 608.2e), so it is admitted
/// when it names the chosen objects and nothing of its own player: see
/// `acts_on_all`. With a reveal of that player's hand first, only a discard of
/// the chosen card can follow.
fn controller_pick(binding: u32, body: &ir::Program) -> Option<Pick<'_>> {
    let mut reveal = None;
    let mut shown = None;
    let mut instructions = body.instructions.as_slice();
    if let Some((first, rest)) = instructions.split_first()
        && let Some(result) = reveals_own_hand(first, binding)
    {
        shown = Some(result);
        reveal = Some(first);
        instructions = rest;
    }
    let (choice, after) = instructions.split_first()?;
    let ir::Instruction::Effect {
        result,
        operation:
            ir::Operation::ChooseObjects {
                player: ir::PlayerRef::AbilityController,
                objects,
                count,
                constraints,
            },
    } = choice
    else {
        return None;
    };
    let (minimum, maximum) = bounds(count, false)?;
    let kinds = one_per_kind(constraints, maximum)?;
    if kinds.is_empty() && maximum != 1 {
        return None;
    }
    let discards = matches!(
        after,
        [ir::Instruction::Effect {
            operation: ir::Operation::DiscardObjects {
                objects: ir::ObjectSet::Selected(chosen),
            },
            ..
        }] if chosen.0 == result.0
    );
    let passes = kinds.is_empty() && passes_control(after, binding, result.0);
    if discards != reveal.is_some()
        || !discards
            && !passes
            && !after
                .iter()
                .all(|instruction| acts_on_all(instruction, binding, result.0))
    {
        return None;
    }
    let objects = match shown {
        Some(shown) => Cow::Owned(of_hand(objects, shown, binding)?),
        None => Cow::Borrowed(objects),
    };
    Some(Pick {
        result: result.0,
        objects,
        may: minimum == 0,
        maximum: 1,
        chooser: Chooser::Controller,
        start: None,
        unchosen: false,
        kinds,
        reveal,
        passes,
        after,
    })
}

/// Whether an instruction of a visit acts on the object that the visit chose
/// and says the same of every player: then the instruction of all visits is
/// one action on all chosen objects.
fn acts_on_all(instruction: &ir::Instruction, binding: u32, chosen: u32) -> bool {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return false;
    };
    let objects = if let ir::Operation::Move { objects, .. }
    | ir::Operation::Destroy { objects, .. }
    | ir::Operation::Sacrifice { objects, .. }
    | ir::Operation::SetTapped { objects, .. }
    | ir::Operation::Reveal { objects } = operation
    {
        objects
    } else if let ir::Operation::CreateContinuousEffect { changes, .. } = operation
        && let [ir::Change::PlayerRule(ir::PlayerRule::PlayPermission { cards, .. })] =
            changes.as_slice()
    {
        cards
    } else {
        return false;
    };
    matches!(objects, ir::ObjectSet::Selected(id) if id.0 == chosen)
        && super::joint_step::holds_for_all(instruction, binding)
}

/// Whether the visited player gains control of the permanent that was chosen
/// for them, and nothing else follows the choice.
fn passes_control(after: &[ir::Instruction], binding: u32, chosen: u32) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(affected),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = after
    else {
        return false;
    };
    let one = matches!(affected,
        ir::ObjectSet::Selected(id)
        | ir::ObjectSet::One(
            ir::ObjectRef::Result {
                result: id,
                index: 0,
                phase: ir::ObjectPhase::After,
            }
            | ir::ObjectRef::ChosenBy { result: id, .. },
        ) if id.0 == chosen);
    one && matches!(changes.as_slice(), [ir::Change::SetController(ir::PlayerRef::Bound(id))] if id.0 == binding)
}

/// The kinds of "an artifact, a creature, and a land", one choice for each.
/// Empty is one choice of any object; `None` is another constraint.
fn one_per_kind(
    constraints: &[ir::SelectionConstraint],
    maximum: u16,
) -> Option<&[ir::ObjectFilter]> {
    if constraints.is_empty() {
        return Some(&[]);
    }
    let [ir::SelectionConstraint::OneForEach(each)] = constraints else {
        return None;
    };
    (!each.is_empty() && each.len() == usize::from(maximum)).then_some(each.as_slice())
}

/// "That player reveals their hand." The result of the reveal.
fn reveals_own_hand(instruction: &ir::Instruction, binding: u32) -> Option<u32> {
    let ir::Instruction::Effect {
        result,
        operation: ir::Operation::Reveal { objects },
    } = instruction
    else {
        return None;
    };
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(id)),
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        } if id.0 == binding
    )
    .then_some(result.0)
}

fn hand_of(binding: u32) -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players {
            zone: ir::EventZone::Hand,
            players: ir::PlayerSet::One(ir::PlayerRef::Bound(ir::LoopBinding(binding))),
        },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Any,
    }
}

/// The revealed cards that are still in the hand are the cards of that hand,
/// because nothing happens between the reveals and the choices.
fn of_hand(objects: &ir::ObjectSet, shown: u32, binding: u32) -> Option<ir::ObjectSet> {
    let ir::ObjectSet::Matching { objects, filter } = objects else {
        return None;
    };
    let ir::ObjectSet::InZone {
        objects,
        zone: ir::EventZone::Hand,
    } = objects.as_ref()
    else {
        return None;
    };
    if !matches!(objects.as_ref(), ir::ObjectSet::Observed(id) if id.0 == shown) {
        return None;
    }
    let mut hand = hand_of(binding);
    if let ir::ObjectSet::Zone { filter: kept, .. } = &mut hand {
        *kept = filter.clone();
    }
    Some(hand)
}

/// In turn order each visit chooses objects for its player. The chosen
/// objects form one selection, so a later instruction acts on all of them at
/// the same time.
///
/// Work: one scan of each player's candidates in that visit, and one pass
/// over the chosen objects for each later instruction.
fn lower_picks(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    pick: &Pick<'_>,
) -> Lowered<()> {
    if choosing_players(domain).is_none() {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine("choices for a selected set of players"),
        ));
    }
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine("choices inside a player loop"),
        ));
    }
    let Some(set) = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let recipients = if pick.passes {
        let tag = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet);
        Some(tag.ok_or_else(|| {
            lowering.refuse(
                "PlayerSet",
                domain,
                NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
            )
        })?)
    } else {
        None
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    // Each hand is shown before the first choice (rule 608.2c).
    if let Some(reveal) = pick.reveal {
        let shown_to = lowering.field("players", |lowering| {
            players::visited_players(lowering, scope, domain)
        })?;
        players::each_player(
            scope,
            shown_to,
            players::Timing::TurnOrder,
            |scope, item| {
                scope.loop_player = Some((binding, item));
                let shown =
                    super::body::lower_instruction(lowering, scope, std::slice::from_ref(reveal));
                scope.loop_player = None;
                shown.map(|_| ())
            },
        )?;
    }
    let order = pick.start.map(|start| {
        start.order(scope).ok_or_else(|| {
            lowering.refuse(
                "PlayerSet",
                domain,
                NodeCapability::Engine("direction that this resolution did not choose"),
            )
        })
    });
    let order = order.transpose()?;
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        order,
        |scope, item| {
            scope.loop_player = Some((binding, item));
            let chooser = match pick.chooser {
                Chooser::VisitedPlayer => item,
                Chooser::Controller => scope.controller(),
            };
            let chosen = pick_one(lowering, scope, pick, (chooser, set));
            scope.loop_player = None;
            if let (Some(chosen), Some(recipients)) = (chosen?, recipients) {
                receives(scope, (chosen, item), recipients);
            }
            Ok(())
        },
    )?;
    let mut chosen = receipt::load(scope, set, ValueType::ObjectSet);
    // One object can be the choice of several kinds or players, and the
    // instructions act on it once.
    if !pick.passes && !pick.unchosen && (pick.start.is_some() || !pick.kinds.is_empty()) {
        chosen = once_each(scope, chosen);
    }
    scope
        .selections
        .insert(pick.result, (chosen, MAXIMUM_BOUNDED_ITEMS));
    match super::play_grant::domain_zone(scope, &pick.objects) {
        Some(zone) => scope.card_selections.insert(pick.result, zone),
        None => scope.card_selections.remove(&pick.result),
    };
    // A later move of chosen library cards records what it took, so "the
    // rest" leaves them out.
    if super::card_sets::library_owner(scope, &pick.objects).is_some() {
        super::card_sets::chose(scope, pick.result);
    }
    if let Some(recipients) = recipients {
        let recipients = receipt::load(scope, recipients, ValueType::PlayerSet);
        operation::apply(
            scope,
            ActionKind::PassControl,
            vec![chosen, recipients],
            MAXIMUM_BOUNDED_ITEMS,
        );
        return Ok(());
    }
    let mut rest = pick.after;
    while !rest.is_empty() {
        let lowered = super::body::lower_instruction(lowering, scope, rest)?;
        rest = &rest[lowered..];
    }
    Ok(())
}

/// The choices of one visit. The result is the chosen set of a visit with one
/// choice.
fn pick_one(
    lowering: &mut Lowering,
    scope: &mut Scope,
    pick: &Pick<'_>,
    (chooser, set): (Register, u16),
) -> Lowered<Option<Register>> {
    let mut choose = |scope: &mut Scope, printed: &ir::ObjectSet| {
        let mut candidates = pickable(lowering, scope, printed)?;
        if pick.unchosen {
            let taken = receipt::load(scope, set, ValueType::ObjectSet);
            candidates = super::choose_domain::without(scope, candidates, taken);
        }
        let chosen = super::choose::select(scope, chooser, candidates, pick.maximum, !pick.may);
        scope.emitter.push(Operation::Capture {
            capture_tag: set,
            value: chosen,
        });
        Ok(chosen)
    };
    if pick.kinds.is_empty() {
        return choose(scope, &pick.objects).map(Some);
    }
    for kind in pick.kinds {
        let of_kind = ir::ObjectSet::Matching {
            objects: Box::new(pick.objects.as_ref().clone()),
            filter: kind.clone(),
        };
        choose(scope, &of_kind)?;
    }
    Ok(None)
}

/// Name the visited player at the place of the permanent chosen for them. A
/// visit without a permanent adds no player, so both lists stay side by side.
fn receives(scope: &mut Scope, (chosen, item): (Register, Register), recipients: u16) {
    let size = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out: size,
        kind: QueryKind::ObjectSetSize,
        inputs: vec![chosen],
    });
    let one = scope.emitter.constant(1);
    let holds = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::CompareInt {
        out: holds,
        left: size,
        right: one,
        comparison: IntegerComparison::Equal,
    });
    let capture = Operation::Capture {
        capture_tag: recipients,
        value: item,
    };
    scope.emitter.push(super::flow::conditional(
        holds,
        false,
        vec![capture],
        Vec::new(),
    ));
}

/// "A card that player owns exiled this way": the cards that the visited
/// player moved are the moved cards that they own, when each visit of that
/// loop moved only cards of its player.
pub(super) fn own_share(scope: &Scope, printed: &ir::ObjectSet) -> Option<ir::ObjectSet> {
    let owned = |filter: &ir::ObjectFilter| matches!(filter, ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(player)) if scope.visits(player));
    let mut share = printed.clone();
    let ir::ObjectSet::Matching { objects, filter } = &mut share else {
        return None;
    };
    let owns = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(owned)
    } else {
        owned(filter)
    };
    let moved = if let ir::ObjectSet::InZone { objects, .. } = objects.as_mut() {
        objects.as_mut()
    } else {
        objects.as_mut()
    };
    let ir::ObjectSet::MovedBy {
        result,
        phase: ir::ObjectPhase::After,
        player,
    } = moved
    else {
        return None;
    };
    if !owns || !scope.visits(player) || !scope.own_card_moves.contains(&result.0) {
        return None;
    }
    *moved = ir::ObjectSet::Transition {
        result: result.clone(),
        phase: ir::ObjectPhase::After,
    };
    Some(share)
}

/// The candidates of one choice.
fn pickable(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    let share = own_share(scope, printed);
    let printed = share.as_ref().unwrap_or(printed);
    let candidates = lowering.field("objects", |lowering| {
        // The cards of one graveyard take the owner test of the zone selector
        // (rule 404.1).
        if let Some(cards) = card_choice::domain(printed)
            && card_choice::hand(cards).is_some()
        {
            return card_choice::candidates(lowering, scope, cards)
                .map(|cards| objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS));
        }
        if let Some((players, filter)) = super::object_domain::graveyard(printed) {
            return super::objects::graveyard_cards(lowering, scope, players, filter)
                .map(|cards| objects::Objects::Set(cards, MAXIMUM_BOUNDED_ITEMS));
        }
        objects::lower_objects(lowering, scope, printed)
    })?;
    let objects::Objects::Set(candidates, _) = candidates else {
        return Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Engine("a choice among objects that are no set"),
        ));
    };
    Ok(candidates)
}

/// The set with each object once.
fn once_each(scope: &mut Scope, set: Register) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![set, set],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

/// The choosers of a loop: a set of players, or one named player alone,
/// "that player" of the event or "target player".
fn loop_choosers(domain: &ir::PlayerSet) -> Option<ChoosingPlayers> {
    if matches!(
        domain,
        ir::PlayerSet::One(ir::PlayerRef::EventSubject | ir::PlayerRef::Target { .. })
    ) {
        return Some(ChoosingPlayers::Named);
    }
    choosing_players(domain)
}

/// The players of a set that the joint choice can ask.
pub(super) fn choosing_players(domain: &ir::PlayerSet) -> Option<ChoosingPlayers> {
    if matches!(domain, ir::PlayerSet::All) {
        Some(ChoosingPlayers::All)
    } else if matches!(
        domain,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some(ChoosingPlayers::Opponents)
    } else if matches!(
        domain,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    ) {
        Some(ChoosingPlayers::Others)
    } else {
        None
    }
}

fn lower_choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &Choice<'_>,
) -> Lowered<()> {
    let Some(choosers) = loop_choosers(domain) else {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine("choice by these players of a loop"),
        ));
    };
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine("the player of a loop outside its visit"),
        ));
    }
    // The engine captures one joint choice in a resolution.
    if holds_joint_choice(scope) {
        return Err(lowering.refuse(
            "Operation",
            body.operation,
            NodeCapability::Engine("second joint choice"),
        ));
    }
    if let Some(kinds) = one_of_each(body, binding) {
        return lower_one_of_each(lowering, scope, domain, binding, body, &kinds);
    }
    let condition = each_player_tested::condition(body.count, body.constraints);
    if condition.is_none() && !body.constraints.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            body.operation,
            NodeCapability::Engine("condition on a choice by each player"),
        ));
    }
    // A condition on the whole answer leaves the number open.
    let number = condition.as_ref().map_or_else(
        || bounds(body.count, body.may),
        |_| Some((0, MAXIMUM_BOUNDED_ITEMS)),
    );
    let Some((minimum, maximum)) = number else {
        return Err(lowering.refuse(
            "Operation",
            body.operation,
            NodeCapability::Engine("count of a choice by each player"),
        ));
    };
    let candidates = lowering.field("objects", |lowering| {
        candidates(lowering, scope, domain, body.objects, binding)
    })?;
    let player = if let ir::PlayerSet::One(named) = domain {
        lowering.field("players", |lowering| {
            players::lower_player(lowering, scope, named)
        })?
    } else {
        scope.controller()
    };
    let (relation, tested) = match &condition {
        Some(condition) if !candidates.hands => (
            choosers.operand() + TESTED_CHOICE,
            each_player_tested::operands(lowering, scope, condition)?,
        ),
        Some(_) => {
            return Err(lowering.refuse(
                "Operation",
                body.operation,
                NodeCapability::Engine("condition on a choice of cards by each player"),
            ));
        }
        None => (choosers.operand(), Vec::new()),
    };
    let bounds = (Bound::Fixed(minimum), Bound::Fixed(maximum));
    let (chosen, unchosen) = emit_choice(
        scope,
        player,
        (relation, tested),
        candidates.objects,
        candidates.hands,
        bounds,
    );
    scope
        .selections
        .insert(body.result.0, (chosen, MAXIMUM_BOUNDED_ITEMS));
    scope.joint_choices.insert(
        body.result.0,
        JointChoice {
            unchosen: Some(unchosen),
            permanents: candidates.permanents,
            hands: candidates.hands,
            single: maximum == 1,
            choosers,
        },
    );
    for &(instruction, may) in &body.actions {
        act(lowering, scope, binding, body.result, instruction, may)?;
        // A player who may act on a card from their own hand did so only if
        // they chose one.
        if may && candidates.hands {
            scope.participation.owners(instruction, chosen);
        }
    }
    Ok(())
}

/// "An artifact, a creature, an enchantment, and a land": the permanents of
/// one choice for each kind, when the loop only chooses. One permanent can be
/// the choice for each kind that it has. A party is not such a choice, because
/// each of its creatures fills one role only.
fn one_of_each(body: &Choice<'_>, binding: u32) -> Option<Vec<ir::ObjectSet>> {
    let [ir::SelectionConstraint::OneForEach(kinds)] = body.constraints else {
        return None;
    };
    // "Lands they control" can name the player around the zone as well.
    let (zone, controlled) = if let ir::ObjectSet::Matching { objects, filter } = body.objects {
        (objects.as_ref(), Some(filter))
    } else {
        (body.objects, None)
    };
    let ir::ObjectSet::Zone {
        scope: zone @ ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: kind @ ir::ObjectKind::Permanent,
        filter,
    } = zone
    else {
        return None;
    };
    let own = controlled.unwrap_or(filter);
    let by_kind = kinds.iter().all(|part| {
        matches!(
            part,
            ir::ObjectFilter::CardType(_)
                | ir::ObjectFilter::Subtype(
                    SubType::Plains
                        | SubType::Island
                        | SubType::Swamp
                        | SubType::Mountain
                        | SubType::Forest
                )
        )
    });
    let every = matches!(body.count, ir::Count::AsManyAsCan(ir::Expr::Constant(count))
        if usize::try_from(*count).is_ok_and(|count| count == kinds.len()));
    let each_kind = by_kind && every && !body.may && !body.actions.iter().any(|(_, may)| *may);
    if !each_kind || !controlled_by_visit(own, binding) {
        return None;
    }
    // The candidates of the choice, then those of each kind.
    let among = |part: Option<&ir::ObjectFilter>| ir::ObjectSet::Zone {
        scope: zone.clone(),
        kind: kind.clone(),
        filter: ir::ObjectFilter::AllOf(
            std::iter::once(filter)
                .chain(controlled)
                .chain(part)
                .cloned()
                .gather(),
        ),
    };
    Some(
        std::iter::once(None)
            .chain(kinds.iter().map(Some))
            .map(among)
            .gather(),
    )
}

/// Whether the filter keeps only permanents of the player of the visit.
pub(super) fn controlled_by_visit(filter: &ir::ObjectFilter, binding: u32) -> bool {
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

/// In turn order each player chooses one permanent of each kind (rule 101.4).
/// The chosen permanents of all players form one selection, and the other
/// candidates form its unchosen part.
///
/// Work: for each player, one scan of the battlefield for each kind, of which
/// there are at most six, and one pass over each result.
fn lower_one_of_each(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &Choice<'_>,
    kinds: &[ir::ObjectSet],
) -> Lowered<()> {
    let choosers = loop_choosers(domain).expect("the caller knows these players");
    let sets = [GATHERED_OBJECTS_CAPTURE, GATHERED_OBJECTS_CAPTURE]
        .map(|first| receipt::gathered_set(scope, first, ValueType::ObjectSet));
    let [Some(chosen), Some(candidates)] = sets else {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    players::each_player_with_order(
        scope,
        visited,
        players::Timing::TurnOrder,
        None,
        |scope, item| {
            scope.loop_player = Some((binding, item));
            let mut visit = || {
                let (every, kinds) = kinds.split_first().expect("the candidates come first");
                let all = set_of(lowering, scope, every)?;
                scope.emitter.push(Operation::Capture {
                    capture_tag: candidates,
                    value: all,
                });
                for kind in kinds {
                    let of_kind = set_of(lowering, scope, kind)?;
                    let one = super::choose::select(scope, item, of_kind, 1, true);
                    scope.emitter.push(Operation::Capture {
                        capture_tag: chosen,
                        value: one,
                    });
                }
                Ok(())
            };
            let lowered = visit();
            scope.loop_player = None;
            lowered
        },
    )?;
    let chosen = receipt::load(scope, chosen, ValueType::ObjectSet);
    let candidates = receipt::load(scope, candidates, ValueType::ObjectSet);
    let unchosen = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out: unchosen,
        objects: candidates,
        predicate: vizier_rules::ObjectPredicate::Not(Box::new(
            vizier_rules::ObjectPredicate::InSet { input: 0 },
        )),
        inputs: vec![chosen],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope
        .selections
        .insert(body.result.0, (chosen, MAXIMUM_BOUNDED_ITEMS));
    scope.joint_choices.insert(
        body.result.0,
        JointChoice {
            unchosen: Some(unchosen),
            // "All other" permanents are those of this set that no player
            // chose.
            permanents: every_players_permanents(body.objects, binding).and_then(|all| {
                if let ir::ObjectSet::Zone { filter, .. } = all {
                    Some(filter)
                } else {
                    None
                }
            }),
            hands: false,
            single: false,
            choosers,
        },
    );
    // What follows the choice in the loop is one instruction of all players,
    // as a later loop over them would be.
    if body.actions.is_empty() {
        return Ok(());
    }
    let later = ir::Instruction::ForEachPlayer {
        players: domain.clone(),
        binding: ir::LoopBinding(binding),
        starting_with: None,
        in_chosen_direction: false,
        body: ir::Program {
            instructions: body.actions.iter().map(|(one, _)| (*one).clone()).gather(),
        },
    };
    super::body::lower_instruction(lowering, scope, std::slice::from_ref(&later)).map(|_| ())
}

fn set_of(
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
            NodeCapability::Engine("a choice among objects that are no set"),
        ));
    };
    Ok(set)
}

/// Whether the body already has its one choice by several players.
pub(super) fn holds_joint_choice(scope: &Scope) -> bool {
    !scope.joint_choices.is_empty() || scope.emitter.asks_players()
}

/// The first joint choice that an instruction of this body reads.
fn read_choice(scope: &Scope, body: &ir::Program) -> Option<ir::ResultId> {
    body.instructions.iter().find_map(|instruction| {
        let ir::Instruction::Effect { operation, .. } = instruction else {
            return None;
        };
        let (ir::Operation::Move { objects, .. }
        | ir::Operation::DiscardObjects { objects }
        | ir::Operation::Sacrifice { objects, .. }
        | ir::Operation::Destroy { objects, .. }
        | ir::Operation::SetTapped { objects, .. }
        | ir::Operation::Reveal { objects }) = operation
        else {
            return None;
        };
        let (ir::ObjectSet::Selected(result)
        | ir::ObjectSet::Unselected(result)
        | ir::ObjectSet::One(ir::ObjectRef::ChosenBy { result, .. })) = objects
        else {
            return None;
        };
        scope
            .joint_choices
            .contains_key(&result.0)
            .then(|| result.clone())
    })
}

/// A later loop over the players who chose. Each of its instructions is again
/// one action on the joint set.
fn lower_consumer(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    choice: &ir::ResultId,
    body: &ir::Program,
) -> Lowered<()> {
    let choosers = scope
        .joint_choices
        .get(&choice.0)
        .map(|joint| joint.choosers);
    if scope.loop_player.is_some() || loop_choosers(domain) != choosers {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Binding("choosing players"),
        ));
    }
    for instruction in &body.instructions {
        act(lowering, scope, binding, choice, instruction, false)?;
    }
    Ok(())
}

/// The operands that only a choice by each player gives a set. The choices of
/// all players form one set. Inside a loop, these operands name one player's
/// own part, which no register holds.
pub(super) fn joint_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Option<Lowered<objects::Objects>> {
    if let Some(others) = all_others(lowering, scope, printed) {
        return Some(others);
    }
    let (result, unchosen) = if let ir::ObjectSet::Unselected(result) = printed {
        (result, true)
    } else if let ir::ObjectSet::Selected(result) | ir::ObjectSet::Recorded(result) = printed {
        (result, false)
    } else {
        return None;
    };
    let choice = scope.joint_choices.get(&result.0)?;
    if scope.loop_player.is_some() {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Binding("loop player's choice"),
        )));
    }
    // The chosen objects are an ordinary selection.
    let set = choice.unchosen.filter(|_| unchosen)?;
    Some(Ok(objects::Objects::Set(set, MAXIMUM_BOUNDED_ITEMS)))
}

/// "All other" permanents: those of a printed battlefield set that no player
/// chose. They are the permanents of the set that were no candidates, and
/// then the unchosen candidates that are in the set.
///
/// Every permanent that was a candidate is chosen or unchosen only when all
/// players chose.
fn all_others(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Option<Lowered<objects::Objects>> {
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    } = printed
    else {
        return None;
    };
    let (domain, choice) = without_chosen(filter)?;
    let joint = scope.joint_choices.get(&choice)?;
    let (Some(candidates), Some(unchosen), ChoosingPlayers::All, None) = (
        joint.permanents.clone(),
        joint.unchosen,
        joint.choosers,
        scope.loop_player,
    ) else {
        return Some(Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Slot("permanents that no player chose"),
        )));
    };
    Some(rest_of_set(
        lowering, scope, printed, &domain, candidates, unchosen,
    ))
}

fn rest_of_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
    domain: &ir::ObjectFilter,
    candidates: ir::ObjectFilter,
    unchosen: Register,
) -> Lowered<objects::Objects> {
    let test = lowering.field("filter", |lowering| {
        filter::lower_performed(lowering, scope, domain)
    })?;
    let kept = objects::select_matching(lowering, scope, unchosen, MAXIMUM_BOUNDED_ITEMS, test)?;
    // Every permanent was a candidate.
    if matches!(candidates, ir::ObjectFilter::Any) {
        return Ok(objects::Objects::Set(kept, MAXIMUM_BOUNDED_ITEMS));
    }
    let no_candidate = ir::ObjectFilter::Not(Box::new(candidates));
    let outside = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: if matches!(domain, ir::ObjectFilter::Any) {
            no_candidate
        } else {
            ir::ObjectFilter::AllOf(vec![domain.clone(), no_candidate])
        },
    };
    let objects::Objects::Set(outside, _) = objects::lower_objects(lowering, scope, &outside)?
    else {
        return Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Slot("permanents that no player chose"),
        ));
    };
    let all = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: all,
        selector: SelectorKind::ObjectSetUnion,
        inputs: vec![outside, kept],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    Ok(objects::Objects::Set(all, MAXIMUM_BOUNDED_ITEMS))
}

/// The rest of a filter that excludes a chosen set, and that choice.
fn without_chosen(filter: &ir::ObjectFilter) -> Option<(ir::ObjectFilter, u32)> {
    let chosen = |part: &ir::ObjectFilter| {
        let ir::ObjectFilter::Not(inner) = part else {
            return None;
        };
        let ir::ObjectFilter::InSet(set) = inner.as_ref() else {
            return None;
        };
        if let ir::ObjectSet::Selected(result) = set.as_ref() {
            Some(result.0)
        } else {
            None
        }
    };
    if let Some(choice) = chosen(filter) {
        return Some((ir::ObjectFilter::Any, choice));
    }
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    let choice = parts.iter().find_map(chosen)?;
    let mut rest = parts
        .iter()
        .filter(|part| chosen(part) != Some(choice))
        .cloned()
        .collect::<Vec<_>>();
    let rest = if rest.len() > 1 {
        ir::ObjectFilter::AllOf(rest)
    } else {
        rest.pop().unwrap_or(ir::ObjectFilter::Any)
    };
    Some((rest, choice))
}

/// The fewest and the most objects that each player chooses. A player who
/// "may" choose an exact number of several objects chooses all or none, and
/// one choice cannot state that.
fn bounds(count: &ir::Count, may: bool) -> Option<(u16, u16)> {
    let bounded = |count: i64| {
        u16::try_from(count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
    };
    match count {
        ir::Count::Exactly(ir::Expr::Constant(count))
        | ir::Count::AsManyAsCan(ir::Expr::Constant(count)) => {
            let count = bounded(*count)?;
            if may {
                (count == 1).then_some((0, 1))
            } else {
                Some((count, count))
            }
        }
        ir::Count::UpTo(ir::Expr::Constant(count)) => bounded(*count).map(|count| (0, count)),
        ir::Count::AnyNumber => Some((0, MAXIMUM_BOUNDED_ITEMS)),
        ir::Count::Exactly(..)
        | ir::Count::All
        | ir::Count::UpTo(..)
        | ir::Count::AtLeast(..)
        | ir::Count::AsManyAsCan(..)
        | ir::Count::PerPlayer { .. }
        | ir::Count::Between { .. } => None,
    }
}

struct Candidates {
    objects: Register,
    permanents: Option<ir::ObjectFilter>,
    /// Cards in the players' hands, which the other players cannot see.
    hands: bool,
}

/// The objects of all players from which each player chooses its own.
fn candidates(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    printed: &ir::ObjectSet,
    binding: u32,
) -> Lowered<Candidates> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Engine("players' own objects beyond one card pile or permanent group"),
        )
    };
    if let Some(cards) = card_choice::domain(printed) {
        let Some((zone, filter)) = card_choice::own_pile(cards, binding) else {
            return Err(refuse(lowering));
        };
        // The binding was proved to be the owner of this pile above. Keep
        // that relation when selecting all graveyards in a single pass.
        if zone == RegionKind::Graveyard
            && let ir::ObjectFilter::ChosenBy {
                kind: ir::ValueKind::CreatureType,
                player: ir::PlayerRef::Bound(chooser),
            } = filter
            && chooser.0 == binding
            && let Some(answers) = scope.chosen_subtypes
        {
            let cards = objects::select_region(
                lowering,
                scope,
                objects::Region::AllGraveyards,
                filter::Filter::default(),
            )?;
            return Ok(Candidates {
                objects: super::player_types::matching(
                    scope,
                    cards,
                    answers,
                    SelectorKind::ObjectsWithOwnersChosenType,
                ),
                permanents: None,
                hands: false,
            });
        }
        let test = lowering.field("filter", |lowering| {
            card_choice::card_filter(lowering, scope, filter)
        })?;
        let held = if zone == RegionKind::Hand {
            let all = players::turn_order(scope);
            let hands = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.require(Capability::RegionQuery);
            scope.emitter.push(Operation::Select {
                out: hands,
                selector: SelectorKind::ObjectsInHandsOfPlayers,
                inputs: vec![all],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            });
            objects::select_matching(lowering, scope, hands, MAXIMUM_BOUNDED_ITEMS, test)?
        } else {
            objects::select_region(lowering, scope, objects::Region::AllGraveyards, test)?
        };
        return Ok(Candidates {
            objects: held,
            permanents: None,
            hands: zone == RegionKind::Hand,
        });
    }
    let Some(all) = every_players_permanents(printed, binding) else {
        return Err(refuse(lowering));
    };
    // A test that still reads the player, such as the greatest value among
    // their own permanents, is read in one visit of each player. "All other"
    // permanents cannot be told of such a set, so the printed filter stays
    // with the player in it.
    if reads_player(&all, binding)
        && let ir::ObjectSet::Zone { filter, .. } = printed
    {
        let held = gather_by_player(lowering, scope, domain, |lowering, scope, item| {
            visit_set(lowering, scope, (binding, item), printed)
        })?;
        return Ok(Candidates {
            objects: held,
            permanents: Some(filter.clone()),
            hands: false,
        });
    }
    let objects::Objects::Set(held, _) = objects::lower_objects(lowering, scope, &all)? else {
        return Err(refuse(lowering));
    };
    let ir::ObjectSet::Zone { filter, .. } = all else {
        return Err(refuse(lowering));
    };
    Ok(Candidates {
        objects: held,
        permanents: Some(filter),
        hands: false,
    })
}

/// Whether the set names the permanents of the loop player.
pub(super) fn names_own_permanents(printed: &ir::ObjectSet, binding: u32) -> bool {
    every_players_permanents(printed, binding).is_some()
}

pub(super) fn reads_player(set: &ir::ObjectSet, binding: u32) -> bool {
    let mut visitor = NamesPlayer {
        binding,
        found: false,
    };
    set.walk(&mut visitor);
    visitor.found
}

struct NamesPlayer {
    binding: u32,
    found: bool,
}

impl Visitor for NamesPlayer {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.found |= matches!(player, ir::PlayerRef::Bound(id) if id.0 == self.binding);
        !self.found
    }
}

/// The candidates of all choosers, read in one visit of each player, so that
/// each test is of that player's own. `own` reads the candidates of the
/// visited player.
///
/// Work: one scan of the battlefield in each visit.
pub(super) fn gather_by_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    own: impl FnOnce(&mut Lowering, &mut Scope, Register) -> Lowered<Register>,
) -> Lowered<Register> {
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine("choices inside a player loop"),
        ));
    }
    let Some(set) = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, domain)
    })?;
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        let value = own(lowering, scope, item)?;
        scope.emitter.push(Operation::Capture {
            capture_tag: set,
            value,
        });
        Ok(())
    })?;
    Ok(receipt::load(scope, set, ValueType::ObjectSet))
}

/// The set of the loop player in one visit.
pub(super) fn visit_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (binding, item): (u32, Register),
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    scope.loop_player = Some((binding, item));
    let own = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, printed)
    });
    scope.loop_player = None;
    let objects::Objects::Set(own, _) = own? else {
        return Err(lowering.refuse(
            "ObjectSet",
            printed,
            NodeCapability::Engine("a choice among objects that are no set"),
        ));
    };
    Ok(own)
}

/// "Permanents they control" without "they control": the engine gives each
/// player its own part.
fn every_players_permanents(printed: &ir::ObjectSet, binding: u32) -> Option<ir::ObjectSet> {
    let ir::ObjectSet::Zone {
        scope,
        kind,
        filter,
    } = printed
    else {
        return None;
    };
    let own = |filter: &ir::ObjectFilter| {
        matches!(
            filter,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Bound(id)))
                if id.0 == binding
        )
    };
    let filter = if let ir::ZoneScope::Players {
        zone: ir::EventZone::Battlefield,
        players: ir::PlayerSet::One(ir::PlayerRef::Bound(id)),
    } = scope
        && id.0 == binding
    {
        filter.clone()
    } else if !matches!(scope, ir::ZoneScope::Shared(ir::EventZone::Battlefield)) {
        return None;
    } else if own(filter) {
        ir::ObjectFilter::Any
    } else if let ir::ObjectFilter::AllOf(parts) = filter
        && parts.iter().any(own)
    {
        let mut rest = parts
            .iter()
            .filter(|part| !own(part))
            .cloned()
            .collect::<Vec<_>>();
        if rest.len() > 1 {
            ir::ObjectFilter::AllOf(rest)
        } else {
            rest.pop().unwrap_or(ir::ObjectFilter::Any)
        }
    } else {
        return None;
    };
    Some(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: kind.clone(),
        filter,
    })
}

/// Emit the choice and load the chosen and the other candidates. `player` is
/// the one that `choosers` is relative to, and `bounds` are the fewest and the
/// most objects of each chooser.
pub(super) fn select_by_players(
    scope: &mut Scope,
    player: Register,
    choosers: ChoosingPlayers,
    candidates: Register,
    hands: bool,
    (minimum, maximum): (u16, u16),
) -> (Register, Register) {
    let bounds = (Bound::Fixed(minimum), Bound::Fixed(maximum));
    select_by_players_bounded(scope, player, choosers, candidates, hands, bounds)
}

/// The fewest or the most objects of one chooser: a printed number, or a
/// register that holds the number that the program computed.
#[derive(Clone, Copy)]
pub(super) enum Bound {
    Fixed(u16),
    Read(Register),
}

impl Bound {
    fn operand(self, scope: &mut Scope) -> Register {
        match self {
            Self::Fixed(count) => scope.emitter.constant(i64::from(count)),
            Self::Read(register) => register,
        }
    }
}

/// One bound of a choice as the instruction prints it.
#[derive(Clone, Copy)]
pub(super) enum CountBound<'a> {
    Fixed(u16),
    Expr(&'a ir::Expr),
}

/// The fewest and the most objects that a printed count lets one chooser
/// name. One choice holds the same bounds for every chooser.
pub(super) fn count_bounds(count: &ir::Count) -> Option<(CountBound<'_>, CountBound<'_>)> {
    let most = CountBound::Fixed(MAXIMUM_BOUNDED_ITEMS);
    Some(match count {
        ir::Count::Exactly(count) | ir::Count::AsManyAsCan(count) => {
            let count = CountBound::Expr(count);
            (count, count)
        }
        ir::Count::UpTo(count) => (CountBound::Fixed(0), CountBound::Expr(count)),
        ir::Count::AnyNumber => (CountBound::Fixed(0), most),
        ir::Count::AtLeast(count) => (CountBound::Expr(count), most),
        ir::Count::Between { minimum, maximum } => {
            (CountBound::Expr(minimum), CountBound::Expr(maximum))
        }
        ir::Count::PerPlayer { .. } | ir::Count::All => return None,
    })
}

/// The operands of both bounds. An exact count is one number, which is read
/// once.
pub(super) fn bound_operands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    minimum: CountBound<'_>,
    maximum: CountBound<'_>,
) -> Lowered<(Bound, Bound)> {
    let fewest = bound_operand(lowering, scope, minimum)?;
    if let (CountBound::Expr(least), CountBound::Expr(most)) = (minimum, maximum)
        && std::ptr::eq(least, most)
    {
        return Ok((fewest, fewest));
    }
    Ok((fewest, bound_operand(lowering, scope, maximum)?))
}

/// A printed or computed number is limited to the number of objects that one
/// choice can hold (rule 107.1b).
fn bound_operand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    bound: CountBound<'_>,
) -> Lowered<Bound> {
    let expr = match bound {
        CountBound::Fixed(count) => return Ok(Bound::Fixed(count)),
        CountBound::Expr(expr) => expr,
    };
    if let ir::Expr::Constant(count) = expr {
        return match u16::try_from(*count)
            .ok()
            .filter(|count| (1..=MAXIMUM_BOUNDED_ITEMS).contains(count))
        {
            Some(count) => Ok(Bound::Fixed(count)),
            None => Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("a count beyond one choice"),
            )),
        };
    }
    let count = lowering.field("choose", |lowering| {
        super::values::nonnegative(lowering, scope, expr)
    })?;
    let limit = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
    let room = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: room,
        left: limit,
        right: count,
    });
    let limited = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out: limited,
        left: limit,
        right: room,
    });
    Ok(Bound::Read(limited))
}

/// [`select_by_players`] with bounds that the program can compute.
pub(super) fn select_by_players_bounded(
    scope: &mut Scope,
    player: Register,
    choosers: ChoosingPlayers,
    candidates: Register,
    hands: bool,
    (minimum, maximum): (Bound, Bound),
) -> (Register, Register) {
    let relation = (choosers.operand(), Vec::new());
    emit_choice(
        scope,
        player,
        relation,
        candidates,
        hands,
        (minimum, maximum),
    )
}

/// The action and its two captured sets. `tested` holds the operands of a
/// condition on each answer.
fn emit_choice(
    scope: &mut Scope,
    player: Register,
    (relation, tested): (i64, Vec<Register>),
    candidates: Register,
    hands: bool,
    (minimum, maximum): (Bound, Bound),
) -> (Register, Register) {
    let relation = scope.emitter.constant(relation);
    let minimum = minimum.operand(scope);
    let maximum = maximum.operand(scope);
    let hands = scope.emitter.constant(i64::from(hands));
    let mut inputs = vec![player, relation, candidates, minimum, maximum, hands];
    inputs.extend(tested);
    operation::apply(
        scope,
        ActionKind::PlayersObjectSelection,
        inputs,
        MAXIMUM_BOUNDED_ITEMS,
    );
    let [chosen, unchosen] =
        [SELECTED_OBJECTS_CAPTURE, UNSELECTED_OBJECTS_CAPTURE].map(|capture_tag| {
            let out = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.capture(CaptureSpec {
                tag: capture_tag,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::ObjectSet,
            });
            scope
                .emitter
                .push(Operation::LoadCapture { out, capture_tag });
            out
        });
    (chosen, unchosen)
}

/// How the action on the joint set is lowered.
#[expect(
    clippy::large_enum_variant,
    reason = "one short-lived value for each instruction of a body"
)]
enum Emission {
    /// By the ordinary owner of the instruction.
    Owner(ir::Instruction),
    /// A discard of each card (rule 701.9a).
    Discard(ir::ObjectSet),
    /// At most one card of each player into that player's library. No library
    /// gets two cards, so no order is chosen (rule 401.4).
    OwnLibrary(ir::ObjectSet, ir::MovementDestination),
}

/// One instruction of the body as an action on the joint set.
struct Action {
    emission: Emission,
    /// The objects leave their zone.
    departs: bool,
    /// The action reads the candidates that no player chose.
    unchosen: bool,
}

/// One step of a body is one action for all players (rule 608.2e). `may` is a
/// step that a player who declined the choice does not take.
fn act(
    lowering: &mut Lowering,
    scope: &mut Scope,
    binding: u32,
    choice: &ir::ResultId,
    instruction: &ir::Instruction,
    may: bool,
) -> Lowered<()> {
    let action = scope
        .joint_choices
        .get(&choice.0)
        .and_then(|joint| joint_action(instruction, binding, choice, joint))
        // A player who declined does nothing with the other objects.
        .filter(|action| !(may && action.unchosen));
    let Some(action) = action else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("step of a joint choice that is no action on each choice"),
        ));
    };
    match action.emission {
        Emission::Owner(instruction) => {
            super::body::lower_instruction(lowering, scope, std::slice::from_ref(&instruction))?;
        }
        Emission::Discard(cards) => discard(lowering, scope, &cards)?,
        Emission::OwnLibrary(cards, destination) => {
            to_own_library(lowering, scope, &cards, &destination)?;
        }
    }
    // A later instruction cannot read objects that left their zone.
    if action.departs && action.unchosen {
        if let Some(joint) = scope.joint_choices.get_mut(&choice.0) {
            joint.unchosen = None;
        }
    } else if action.departs {
        scope.selections.remove(&choice.0);
    }
    Ok(())
}

/// Discard every card of the set. The proposals of one pass commit together.
fn discard(lowering: &mut Lowering, scope: &mut Scope, cards: &ir::ObjectSet) -> Lowered<()> {
    let objects::Objects::Set(set, maximum) = objects::lower_objects(lowering, scope, cards)?
    else {
        return Err(lowering.refuse("ObjectSet", cards, NodeCapability::Slot("discarded cards")));
    };
    discard_each(scope, set, maximum);
    Ok(())
}

/// Discard each card of one set (rule 701.9a).
pub(super) fn discard_each(scope: &mut Scope, cards: Register, maximum: u16) {
    super::discard_share::keep(scope, cards);
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::DiscardProposal);
    scope.emitter.open_block();
    scope.emitter.push(Operation::ProposeEvent {
        kind: ProposalKind::Discard,
        inputs: vec![item],
    });
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: cards,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
}

/// A discard by several players beside other instructions. Each of them
/// chooses `count` cards of their own hand in turn order, and then all chosen
/// cards are discarded at the same time (rules 101.4 and 701.9a). A player
/// with fewer cards discards all of them (rule 609.3).
///
/// Work: one scan of the hands of all players and one pass over the chosen
/// cards.
pub(super) fn discard_from_hands(scope: &mut Scope, choosers: ChoosingPlayers, count: Bound) {
    let all = players::turn_order(scope);
    let hands = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::RegionQuery);
    scope.emitter.push(Operation::Select {
        out: hands,
        selector: SelectorKind::ObjectsInHandsOfPlayers,
        inputs: vec![all],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    let player = scope.controller();
    let (chosen, _) =
        select_by_players_bounded(scope, player, choosers, hands, true, (count, count));
    discard_each(scope, chosen, MAXIMUM_BOUNDED_ITEMS);
    scope.joint_discard = Some(chosen);
}

/// Each card goes to its owner's library. All cards move as one event.
fn to_own_library(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cards: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    objects::lower_objects(lowering, scope, cards)?.each(
        lowering,
        scope,
        |lowering, scope, card| {
            lowering.field("destination", |lowering| {
                movement::lower_move(lowering, scope, card, destination, false)
            })
        },
    )
}

/// Read one instruction of the body for all players. `None` is an instruction
/// that does not act on the choice of each player.
fn joint_action(
    instruction: &ir::Instruction,
    binding: u32,
    choice: &ir::ResultId,
    joint: &JointChoice,
) -> Option<Action> {
    let ir::Instruction::Effect { result, operation } = instruction else {
        return None;
    };
    let permanents = joint.permanents.is_some();
    let owner = |operation: ir::Operation| {
        Emission::Owner(ir::Instruction::Effect {
            result: result.clone(),
            operation,
        })
    };
    let mut operation = operation.clone();
    let (emission, departs, unchosen) = if let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
    } = &mut operation
    {
        if !qualifiers.is_empty() {
            return None;
        }
        let unchosen = joint_set(objects, binding, choice)?;
        if !permanents {
            to_owner(destination, binding);
        }
        let emission = if !permanents && joint.single && !unchosen && top_or_bottom(destination) {
            Emission::OwnLibrary(objects.clone(), destination.clone())
        } else {
            owner(operation)
        };
        (emission, true, unchosen)
    } else if let ir::Operation::DiscardObjects { objects } = &mut operation {
        if !joint.hands {
            return None;
        }
        let unchosen = joint_set(objects, binding, choice)?;
        (Emission::Discard(objects.clone()), true, unchosen)
    } else if let ir::Operation::Sacrifice {
        players,
        objects,
        choose: None,
    } = &mut operation
    {
        let own = matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding
        );
        if !permanents || !own {
            return None;
        }
        *players = ir::PlayerSet::All;
        let unchosen = joint_set(objects, binding, choice)?;
        (owner(operation), true, unchosen)
    } else if let ir::Operation::Destroy { objects, .. } = &mut operation {
        if !permanents {
            return None;
        }
        let unchosen = joint_set(objects, binding, choice)?;
        (owner(operation), true, unchosen)
    } else if let ir::Operation::SetTapped { objects, .. } = &mut operation {
        if !permanents {
            return None;
        }
        let unchosen = joint_set(objects, binding, choice)?;
        (owner(operation), false, unchosen)
    } else if let ir::Operation::Reveal { objects } = &mut operation {
        let unchosen = joint_set(objects, binding, choice)?;
        (owner(operation), false, unchosen)
    } else {
        return None;
    };
    Some(Action {
        emission,
        departs,
        unchosen,
    })
}

fn top_or_bottom(destination: &ir::MovementDestination) -> bool {
    matches!(
        destination,
        ir::MovementDestination::Library {
            position: ir::LibraryPosition::Top | ir::LibraryPosition::Bottom,
            order: ir::MovementOrder::DestinationDefault,
            ..
        }
    )
}

/// Name the joint set that this operand reads. The answer says whether it is
/// the set of the other candidates.
fn joint_set(objects: &mut ir::ObjectSet, binding: u32, choice: &ir::ResultId) -> Option<bool> {
    if let ir::ObjectSet::Selected(result) = objects {
        return (result.0 == choice.0).then_some(false);
    }
    if let ir::ObjectSet::Unselected(result) = objects {
        return (result.0 == choice.0).then_some(true);
    }
    let ir::ObjectSet::One(ir::ObjectRef::ChosenBy {
        result,
        chooser: ir::PlayerRef::Bound(chooser),
    }) = objects
    else {
        return None;
    };
    if result.0 != choice.0 || chooser.0 != binding {
        return None;
    }
    *objects = ir::ObjectSet::Selected(choice.clone());
    Some(false)
}

/// A card in a player's hand or graveyard is that player's own card, so
/// "under their control" and "to their hand" name its owner.
fn to_owner(destination: &mut ir::MovementDestination, binding: u32) {
    let own =
        |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding);
    if let ir::MovementDestination::Battlefield { controller, .. } = destination
        && matches!(controller, ir::EntryController::Player(player) if own(player))
    {
        *controller = ir::EntryController::Owner;
    }
    let hand = if let ir::MovementDestination::Hand { player, arrival } = destination
        && own(player)
    {
        Some(arrival.clone())
    } else {
        None
    };
    if let Some(arrival) = hand {
        *destination = ir::MovementDestination::OwnersHand(arrival);
    }
}
