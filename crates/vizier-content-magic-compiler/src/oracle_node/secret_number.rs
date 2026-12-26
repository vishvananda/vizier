//! "Each player secretly chooses a number. Then those numbers are revealed."
//! The choice is one hidden ballot over numbers (rule 101.4). Its captures
//! are the highest and the lowest number and who chose each of them.
use super::bindings::Scope;
use super::voting;
use ir::{PlayerRef, PlayerSet};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, MAXIMUM_CHOSEN_NUMBER, Operation, QueryKind, Register,
    TALLIED_PLAYERS_CAPTURE, VOTE_FIRST_COUNT_CAPTURE, VOTE_FIRST_VOTERS_CAPTURE,
    VOTE_SECOND_COUNT_CAPTURE, VOTE_SECOND_VOTERS_CAPTURE, ValueType, VoteDomain,
};

/// The printed range of a number. A number with no upper bound is offered up
/// to the greatest number that one choice holds.
fn range(options: &[ir::Operand]) -> Option<(u8, u8)> {
    let (mut lowest, mut highest) = (0, MAXIMUM_CHOSEN_NUMBER);
    for option in options {
        let ir::Operand::Comparison(kind, ir::Expr::Constant(value)) = option else {
            return None;
        };
        let value = u8::try_from(*value).ok()?;
        match *kind {
            ir::Comparison::GreaterOrEqual => lowest = value,
            ir::Comparison::Greater => lowest = value.checked_add(1)?,
            ir::Comparison::LessOrEqual => highest = value,
            ir::Comparison::Less
            | ir::Comparison::Equal
            | ir::Comparison::NotEqual
            | ir::Comparison::SameParity
            | ir::Comparison::DifferentParity => return None,
        }
    }
    Some((lowest, highest))
}

/// A loop over all players or all opponents in which each one secretly
/// chooses a number.
pub(super) fn domain(instruction: &ir::Instruction) -> Option<VoteDomain> {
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
    let opponents_only = matches!(
        players,
        PlayerSet::OpponentsOf(PlayerRef::AbilityController)
    );
    if !(opponents_only || matches!(players, PlayerSet::All)) {
        return None;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers: PlayerSet::One(PlayerRef::Bound(chooser)),
                    kind: ir::ValueKind::Number,
                    terms,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if chooser.0 != binding.0
        || !matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1)))
        || !terms.secret
        || terms.ordered
        || terms.random
        || terms.unchosen
        || !terms.except.is_empty()
    {
        return None;
    }
    let (lowest, highest) = range(&terms.options)?;
    let domain = VoteDomain::Number {
        lowest,
        highest,
        opponents_only,
    };
    domain.is_valid().then_some(domain)
}

fn load(scope: &mut Scope, tag: u16, value_type: ValueType) -> Register {
    scope.emitter.capture(CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type,
    });
    let out = scope.emitter.register(value_type);
    scope.emitter.push(Operation::LoadCapture {
        out,
        capture_tag: tag,
    });
    out
}

/// "A player with the highest number": whether the member or the controller
/// is among those who chose it.
fn chose(scope: &mut Scope, player: Register, highest: bool) -> Register {
    let tag = if highest {
        VOTE_FIRST_VOTERS_CAPTURE
    } else {
        VOTE_SECOND_VOTERS_CAPTURE
    };
    let voters = load(scope, tag, ValueType::PlayerSet);
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerInSet,
        inputs: vec![player, voters],
    });
    out
}

/// The tests of who chose an extreme number. "Each player who didn't choose
/// the lowest number" names the member as one of the set of those who did.
pub(super) fn condition(scope: &mut Scope, condition: &ir::Condition) -> Option<Register> {
    if !voting::chooses_numbers(scope) {
        return None;
    }
    let (player, highest) = if let ir::Condition::ChoseExtreme { player, highest } = condition {
        (player, *highest)
    } else if let ir::Condition::PlayerIn {
        player,
        players: PlayerSet::Matching { binding, condition },
    } = condition
        && let ir::Condition::ChoseExtreme {
            player: PlayerRef::Bound(named),
            highest,
        } = condition.as_ref()
        && named.0 == binding.0
    {
        (player, *highest)
    } else {
        return None;
    };
    let player = if let PlayerRef::Bound(binding) = player {
        scope
            .loop_player
            .filter(|(bound, _)| *bound == binding.0)?
            .1
    } else if matches!(player, PlayerRef::AbilityController) {
        scope.controller()
    } else {
        return None;
    };
    Some(chose(scope, player, highest))
}

/// "The highest number": the greatest or the least of the chosen numbers.
pub(super) fn aggregate(
    scope: &mut Scope,
    players: &PlayerSet,
    number: &ir::PlayerNumber,
    aggregation: &ir::Aggregation,
) -> Option<Register> {
    if !voting::chooses_numbers(scope)
        || !matches!(players, PlayerSet::All)
        || !matches!(number, ir::PlayerNumber::ChosenNumber)
    {
        return None;
    }
    let tag = match aggregation {
        ir::Aggregation::Maximum => VOTE_FIRST_COUNT_CAPTURE,
        ir::Aggregation::Minimum => VOTE_SECOND_COUNT_CAPTURE,
        ir::Aggregation::Sum => return None,
    };
    Some(load(scope, tag, ValueType::Int))
}

/// The number that the member of a loop chose: the list of the voters holds
/// each of them once for each unit of their number.
pub(super) fn of_member(
    scope: &mut Scope,
    player: &PlayerRef,
    number: &ir::PlayerNumber,
) -> Option<Register> {
    let PlayerRef::Bound(binding) = player else {
        return None;
    };
    if !voting::chooses_numbers(scope) || !matches!(number, ir::PlayerNumber::ChosenNumber) {
        return None;
    }
    let (_, member) = scope.loop_player.filter(|(bound, _)| *bound == binding.0)?;
    let tally = load(scope, TALLIED_PLAYERS_CAPTURE, ValueType::PlayerSet);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::PlayerCount,
        inputs: vec![member, tally],
    });
    Some(out)
}
