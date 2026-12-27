//! "Each player secretly chooses ... Then those choices are revealed." The
//! choices of all players are one hidden ballot over objects. Its capture is
//! each object that a player named (rules 101.4 and 700.2).
use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::voting;
use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet};
use oracle_ir_grammar::model::ir;
use vizier_rules::{SecretVoters, VoteDomain};

/// The players of a loop whose members each choose in secret: everyone, the
/// opponents, or "you and target opponent".
pub(super) fn voters(players: &PlayerSet) -> Option<SecretVoters> {
    if matches!(players, PlayerSet::All) {
        return Some(SecretVoters::Everyone);
    }
    if matches!(
        players,
        PlayerSet::OpponentsOf(PlayerRef::AbilityController)
    ) {
        return Some(SecretVoters::Opponents);
    }
    let PlayerSet::Union(parts) = players else {
        return None;
    };
    matches!(
        parts.as_slice(),
        [
            PlayerSet::One(PlayerRef::AbilityController),
            PlayerSet::One(PlayerRef::Target { index: 0, .. })
        ]
    )
    .then_some(SecretVoters::ControllerAndTarget)
}

/// One instruction in which each member of a loop secretly chooses one object:
/// the members, the binding of one member and the set that they choose from.
struct Choice<'a> {
    voters: SecretVoters,
    binding: u32,
    set: &'a ObjectSet,
}

fn choice(instruction: &ir::Instruction) -> Option<Choice<'_>> {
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
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers: PlayerSet::One(PlayerRef::Bound(chooser)),
                    kind: ir::ValueKind::Object,
                    terms,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [ir::Operand::Objects(set)] = terms.options.as_slice() else {
        return None;
    };
    (chooser.0 == binding.0
        && matches!(terms.count, ir::ChoiceCount::Exactly(ir::Expr::Constant(1)))
        && terms.secret
        && !terms.ordered
        && !terms.random
        && !terms.unchosen
        && terms.except.is_empty())
    .then_some(Choice {
        voters: voters(players)?,
        binding: binding.0,
        set,
    })
}

/// The set of one choice without the part that names the controller of the
/// object relative to the chooser, and whether that part asks for an object of
/// the chooser (`Some(true)`) or of another player (`Some(false)`).
fn relation(choice: &Choice<'_>) -> Option<(bool, ObjectSet)> {
    let ObjectSet::Zone {
        scope,
        kind,
        filter: Filter::AllOf(parts),
    } = choice.set
    else {
        return None;
    };
    let mut own = None;
    let mut rest = Vec::new();
    for part in parts {
        let related = if let Filter::ControlledBy(players) = part {
            if matches!(players, PlayerSet::One(PlayerRef::Bound(member)) if member.0 == choice.binding)
            {
                Some(true)
            } else if matches!(players, PlayerSet::OthersThan(PlayerRef::Bound(member)) if member.0 == choice.binding)
            {
                Some(false)
            } else {
                None
            }
        } else {
            None
        };
        match related {
            Some(related) if own.is_none() => own = Some(related),
            Some(_) => return None,
            None => rest.push(part.clone()),
        }
    }
    let filter = if rest.len() == 1 {
        rest.pop()?
    } else if rest.is_empty() {
        return None;
    } else {
        Filter::AllOf(rest)
    };
    Some((
        own?,
        ObjectSet::Zone {
            scope: scope.clone(),
            kind: kind.clone(),
            filter,
        },
    ))
}

/// The secret choice of an object that starts at `rest`, and how many
/// instructions it takes. A player who chooses one object of their own and one
/// of another player makes both choices before any choice is revealed, so the
/// two instructions are one ballot.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rest: &[ir::Instruction],
) -> Option<Lowered<usize>> {
    let first = choice(rest.first()?)?;
    let pair = rest.get(1).and_then(choice).and_then(|second| {
        let (true, own) = relation(&first)? else {
            return None;
        };
        let (false, others) = relation(&second)? else {
            return None;
        };
        // The syntax types have no equality; their serialized forms do.
        let same = serde_json::to_value(&own).ok() == serde_json::to_value(&others).ok();
        (first.voters == second.voters && same).then_some(own)
    });
    let (set, own_and_other, taken) = match &pair {
        Some(set) => (set, true, 2),
        None => (first.set, false, 1),
    };
    let domain = VoteDomain::Chosen {
        voters: first.voters,
        own_and_other,
    };
    Some(
        lowering
            .field("body", |lowering| {
                voting::begin_choices(lowering, scope, &rest[0], domain, set)
            })
            .map(|()| taken),
    )
}
