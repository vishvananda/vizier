//! "For each player, choose friend or foe." The controller of the spell says
//! for each player, in turn order, whether that player is a friend (rule
//! 608.2d). A later loop over the friends or the foes tests that set.
//!
//! A loop over one of those sets gathers in turn order what each member
//! chooses, or what each member holds, and then one action takes all of it
//! (rules 101.4 and 608.2e).
//!
//! Work: one decision and one capture for each player, and for each loop one
//! visit of each player.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE, MAXIMUM_BOUNDED_ITEMS, Operation, Register,
    ValueType,
};

use super::bindings::Scope;
use super::body::lower_program;
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment;
use super::tokens::copy;
use super::{card_choice, choose, objects, players, receipt};

/// The set of the friends of this program.
#[derive(Debug, Clone, Copy)]
pub(super) struct Friends(u16);

impl Friends {
    /// The reads of the set and of whether `member` is in it.
    pub(super) fn test(self, scope: &mut Scope, member: Register) -> Test {
        scope.emitter.open_block();
        let set = receipt::load(scope, self.0, ValueType::PlayerSet);
        let holds = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::Query {
            out: holds,
            kind: vizier_rules::QueryKind::PlayerInSet,
            inputs: vec![member, set],
        });
        Test {
            reads: scope.emitter.close_block(),
            holds,
        }
    }
}

pub(super) struct Test {
    pub(super) reads: Vec<Operation>,
    pub(super) holds: Register,
}

/// Whether the word names a friend: `None` is neither word.
pub(super) fn word(option: &ir::VoteOption) -> Option<bool> {
    let ir::VoteOption::Word(word) = option else {
        return None;
    };
    (word == "Friend" || word == "Foe").then(|| word == "Friend")
}

fn is_friend_or_foe(instruction: &ir::Instruction) -> bool {
    matches!(instruction, ir::Instruction::Effect {
        operation: ir::Operation::ChooseValue {
            choosers: ir::PlayerSet::All,
            kind: ir::ValueKind::Word,
            terms,
        },
        ..
    } if matches!(terms.options.as_slice(), [
            ir::Operand::Text(friend),
            ir::Operand::Text(foe),
        ] if friend == "Friend" && foe == "Foe")
        && terms.except.is_empty()
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1)))
        && !terms.secret
        && !terms.unchosen
        && !terms.random
        && !terms.ordered)
}

/// `None` is another instruction.
pub(super) fn choose(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    if !is_friend_or_foe(instruction) || !super::chosen::can_ask(lowering, scope) {
        return None;
    }
    if scope.loop_player.is_some() || scope.friends.is_some() {
        return None;
    }
    let set = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)?;
    let visited = match players::visited_players(lowering, scope, &ir::PlayerSet::All) {
        Ok(visited) => visited,
        Err(error) => return Some(Err(error)),
    };
    let controller = scope.controller();
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        let friend = accepted_payment::ask(scope, controller);
        scope.emitter.open_block();
        scope.emitter.push(Operation::Capture {
            capture_tag: set,
            value: item,
        });
        let operations = scope.emitter.close_block();
        scope.emitter.push(super::flow::conditional(
            friend,
            false,
            operations,
            Vec::new(),
        ));
    });
    scope.friends = Some(Friends(set));
    Some(Ok(()))
}

/// The gathered set of a loop, and the choice of one member, as selections
/// of results that no instruction of a card has.
const GATHERED: ir::ResultId = ir::ResultId(u32::MAX - 101);
const OWN_PICK: ir::ResultId = ir::ResultId(u32::MAX - 102);

/// What each member gives to the one action after the loop.
struct Gather<'a> {
    printed: &'a ir::ObjectSet,
    /// Whether the member chooses one object of `printed`.
    chooses: bool,
    /// Whether the member gives what they did not choose.
    rest: bool,
    /// The selection that the action reads.
    result: ir::ResultId,
}

fn one(count: &ir::Count) -> bool {
    matches!(
        count,
        ir::Count::Exactly(ir::Expr::Constant(1)) | ir::Count::AsManyAsCan(ir::Expr::Constant(1))
    )
}

/// What the body gathers and the action that takes it. `None` is another body.
fn parts(binding: u32, body: &ir::Program) -> Option<(Gather<'_>, ir::Instruction)> {
    let visited = |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(bound) if bound.0 == binding);
    if let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::ChooseObjects {
                    player,
                    objects,
                    count,
                    constraints,
                },
        },
        moved @ ir::Instruction::Effect {
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::Selected(selected),
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    {
        let gather = Gather {
            printed: objects,
            chooses: true,
            rest: false,
            result: result.clone(),
        };
        return (visited(player) && one(count) && constraints.is_empty() && selected.0 == result.0)
            .then(|| (gather, moved.clone()));
    }
    let [only @ ir::Instruction::Effect { result, operation }] = body.instructions.as_slice()
    else {
        return None;
    };
    if let ir::Operation::PutCounters { placements } = operation {
        let [placement] = placements.as_slice() else {
            return None;
        };
        let ir::Recipients::Objects(printed) = &placement.recipients else {
            return None;
        };
        if placement.selection.is_some() || !matches!(placement.amount, ir::Expr::Constant(_)) {
            return None;
        }
        let mut placement = placement.clone();
        placement.recipients = ir::Recipients::Objects(ir::ObjectSet::Selected(GATHERED));
        let gather = Gather {
            printed,
            chooses: false,
            rest: false,
            result: GATHERED,
        };
        let action = ir::Instruction::Effect {
            result: result.clone(),
            operation: ir::Operation::PutCounters {
                placements: vec![placement],
            },
        };
        return Some((gather, action));
    }
    // "Chooses an untapped creature they control, then taps the rest."
    let ir::Operation::WithSelections { steps, action } = operation else {
        return None;
    };
    let ([step], ir::Operation::SetTapped { objects, tapped }) =
        (steps.as_slice(), action.as_ref())
    else {
        return None;
    };
    let ir::ObjectSet::Difference {
        objects: all,
        excluding,
    } = objects
    else {
        return None;
    };
    let chooses = matches!(&step.chooser, ir::SelectionChooser::Players(ir::PlayerSet::One(player)) if visited(player))
        && one(&step.count)
        && step.constraints.is_empty()
        // The printed set and the set that the rest comes from are one.
        && serde_json::to_value(all).ok() == serde_json::to_value(&step.objects).ok()
        && matches!(excluding.as_ref(), ir::ObjectSet::Prepared(id) if id.0 == step.binding.0);
    if !chooses {
        return None;
    }
    let mut taps = only.clone();
    if let ir::Instruction::Effect { operation, .. } = &mut taps {
        *operation = ir::Operation::SetTapped {
            objects: ir::ObjectSet::Selected(GATHERED),
            tapped: *tapped,
        };
    }
    let gather = Gather {
        printed: &step.objects,
        chooses: true,
        rest: true,
        result: GATHERED,
    };
    Some((gather, taps))
}

/// `None` is another instruction.
pub(super) fn lower_loop(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
) -> Option<Lowered<()>> {
    scope.friends?;
    let ir::Instruction::ForEachPlayer {
        players: domain @ ir::PlayerSet::Matching { condition, .. },
        binding,
        starting_with: None,
        in_chosen_direction: false,
        body,
    } = instruction
    else {
        return None;
    };
    let ir::Condition::VotedFor { option, .. } = condition.as_ref() else {
        return None;
    };
    word(option)?;
    if scope.loop_player.is_some() {
        return None;
    }
    if let Some(printed) = copy::chosen_by_controller(binding.0, body) {
        let gather = Gather {
            printed,
            chooses: true,
            rest: false,
            result: GATHERED,
        };
        return Some(
            gather_set(lowering, scope, domain, binding.0, &gather)
                .map(|set| copy::create_by_controllers(scope, set)),
        );
    }
    let (gather, action) = parts(binding.0, body)?;
    Some(lower_gathered(
        lowering, scope, domain, binding.0, &gather, action,
    ))
}

fn gather_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    gather: &Gather<'_>,
) -> Lowered<Register> {
    let Some(tag) = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = players::visited_players(lowering, scope, domain)?;
    let mut lowered = Ok(());
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.loop_player = Some((binding, item));
        lowered = member(lowering, scope, item, gather).map(|given| capture(scope, tag, given));
        scope.loop_player = None;
    });
    lowered?;
    Ok(receipt::load(scope, tag, ValueType::ObjectSet))
}

fn lower_gathered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    gather: &Gather<'_>,
    action: ir::Instruction,
) -> Lowered<()> {
    let set = gather_set(lowering, scope, domain, binding, gather)?;
    scope
        .selections
        .insert(gather.result.0, (set, MAXIMUM_BOUNDED_ITEMS));
    // The cards of a choice among graveyard cards stay cards of that zone.
    match super::play_grant::domain_zone(scope, gather.printed) {
        Some(zone) => scope.card_selections.insert(gather.result.0, zone),
        None => scope.card_selections.remove(&gather.result.0),
    };
    let program = ir::Program {
        instructions: vec![action],
    };
    lowering.field("body", |lowering| lower_program(lowering, scope, &program))
}

/// The objects that the member of this visit gives to the action.
fn member(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: Register,
    gather: &Gather<'_>,
) -> Lowered<Register> {
    let candidates = members(lowering, scope, gather.printed)?;
    if !gather.chooses {
        return Ok(candidates);
    }
    let chosen = choose::select(scope, player, candidates, 1, true);
    if !gather.rest {
        return Ok(chosen);
    }
    scope.selections.insert(OWN_PICK.0, (chosen, 1));
    let rest = ir::ObjectSet::Difference {
        objects: Box::new(gather.printed.clone()),
        excluding: Box::new(ir::ObjectSet::Selected(OWN_PICK)),
    };
    let rest = members(lowering, scope, &rest);
    scope.selections.remove(&OWN_PICK.0);
    rest
}

fn capture(scope: &mut Scope, tag: u16, value: Register) {
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value,
    });
}

fn members(
    lowering: &mut Lowering,
    scope: &mut Scope,
    printed: &ir::ObjectSet,
) -> Lowered<Register> {
    if let Some(cards) = card_choice::domain(printed) {
        return card_choice::candidates(lowering, scope, cards);
    }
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
