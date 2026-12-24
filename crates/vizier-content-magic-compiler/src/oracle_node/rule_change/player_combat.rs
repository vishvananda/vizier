//! "Can't attack unless defending player controls a blue permanent" and "can't
//! block unless you control more lands than attacking player" (rules 508.1c
//! and 509.1b). The program states the rule and the permanents that it
//! counts. The engine reads it for each pair that is declared.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, PlayerCombatRule, Program, ProgramKind, ProhibitedAct};

use crate::gather::Gather as _;
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::Lowering;
use crate::oracle_node::filter::{self, Input, Reads};

/// The player that a count is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    You,
    Defender,
    Attacker,
}

/// The described permanents of one player.
struct Counted {
    who: Who,
    filter: ir::ObjectFilter,
}

/// What a condition says about players.
#[expect(
    clippy::large_enum_variant,
    reason = "one value lives while one condition is lowered"
)]
enum Fact {
    /// The player controls a described permanent.
    Controls(Counted),
    /// The first player controls more of them than the second.
    More(Counted, Counted),
    Monarch,
    Poisoned,
    /// The player has at least this many cards in the graveyard.
    Graveyard(Who, i64),
}

/// The program of a rule about a player, or `None` for every other rule and
/// for a condition that no rule of this kind states.
pub(in crate::oracle_node) fn lower(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
) -> Option<Program> {
    if let ir::RuleChange::Prohibit(ir::ObjectAction::Attack(
        ir::AttackDefenders::DefendingPlayers(ir::PlayerSet::Matching { binding, condition }),
    )) = rule
    {
        let bound = |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding.0);
        return attack(lowering, condition, &bound);
    }
    if let ir::RuleChange::CantAttackDefenderIf(condition) = rule {
        let defending = |player: &ir::PlayerRef| {
            matches!(player, ir::PlayerRef::DefendingPlayerOf(object)
                if matches!(object.as_ref(), ir::ObjectRef::Source))
        };
        return attack(lowering, condition, &defending);
    }
    if let ir::RuleChange::BlocksOnlyIf(condition) = rule {
        let none = |_: &ir::PlayerRef| false;
        let Fact::More(first, second) = fact(condition, &none)? else {
            return None;
        };
        if first.who != Who::You || second.who != Who::Attacker {
            return None;
        }
        return same(lowering, PlayerCombatRule::BlockUnlessMore, &first, &second);
    }
    let ir::RuleChange::BlockedByDefender {
        players: ir::PlayerSet::Matching { binding, condition },
        unless,
    } = rule
    else {
        return None;
    };
    let bound =
        |player: &ir::PlayerRef| matches!(player, ir::PlayerRef::Bound(id) if id.0 == binding.0);
    let Fact::Controls(counted) = fact(condition, &bound)? else {
        return None;
    };
    if counted.who != Who::Defender {
        return None;
    }
    let rule = if *unless {
        PlayerCombatRule::BlockedUnlessControls
    } else {
        PlayerCombatRule::BlockedIfControls
    };
    program(lowering, rule, Some(&counted.filter))
}

/// A ban on a defending player, whom `defender` names in the condition.
fn attack(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    defender: &dyn Fn(&ir::PlayerRef) -> bool,
) -> Option<Program> {
    let (negated, condition) = if let ir::Condition::Not(inner) = condition {
        (true, inner.as_ref())
    } else {
        (false, condition)
    };
    match fact(condition, defender)? {
        Fact::Controls(counted) if counted.who == Who::Defender => {
            let rule = if negated {
                PlayerCombatRule::AttackUnlessControls
            } else {
                PlayerCombatRule::AttackIfControls
            };
            program(lowering, rule, Some(&counted.filter))
        }
        Fact::More(first, second)
            if negated && first.who == Who::You && second.who == Who::Defender =>
        {
            same(
                lowering,
                PlayerCombatRule::AttackUnlessMore,
                &first,
                &second,
            )
        }
        Fact::Monarch if negated => program(lowering, PlayerCombatRule::AttackUnlessMonarch, None),
        Fact::Poisoned if negated => {
            program(lowering, PlayerCombatRule::AttackUnlessPoisoned, None)
        }
        Fact::Graveyard(Who::Defender, least) if negated => {
            counted_program(PlayerCombatRule::AttackUnlessGraveyard, least)
        }
        Fact::Controls(_)
        | Fact::More(..)
        | Fact::Monarch
        | Fact::Poisoned
        | Fact::Graveyard(..) => None,
    }
}

/// One player's permanents of either description: "an artifact or an
/// enchantment".
fn either(described: impl Iterator<Item = Option<Counted>>) -> Option<Counted> {
    let mut who = None;
    let mut filters = Vec::new();
    for counted in described {
        let counted = counted?;
        if who.is_some_and(|who| who != counted.who) {
            return None;
        }
        who = Some(counted.who);
        filters.push(counted.filter);
    }
    Some(Counted {
        who: who?,
        filter: ir::ObjectFilter::AnyOf(filters),
    })
}

fn fact(condition: &ir::Condition, defender: &dyn Fn(&ir::PlayerRef) -> bool) -> Option<Fact> {
    if let ir::Condition::AnyOf(parts) = condition {
        return either(parts.iter().map(|part| match fact(part, defender)? {
            Fact::Controls(counted) => Some(counted),
            Fact::More(..) | Fact::Monarch | Fact::Poisoned | Fact::Graveyard(..) => None,
        }))
        .map(Fact::Controls);
    }
    if let ir::Condition::PlayerState { player, state } = condition {
        if !defender(player) {
            return None;
        }
        if matches!(state, ir::PlayerState::Monarch) {
            return Some(Fact::Monarch);
        }
        return matches!(state, ir::PlayerState::Poisoned).then_some(Fact::Poisoned);
    }
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test: ir::NumberTest::Compare { comparison, value },
    } = condition
    else {
        return None;
    };
    if matches!(comparison, ir::Comparison::GreaterOrEqual)
        && let ir::Expr::Constant(least) = value
        && let Some(who) = graveyard(objects, defender)
    {
        return Some(Fact::Graveyard(who, *least));
    }
    let first = counted(objects, defender)?;
    if matches!(comparison, ir::Comparison::GreaterOrEqual)
        && matches!(value, ir::Expr::Constant(1))
    {
        return Some(Fact::Controls(first));
    }
    let ir::Expr::CountObjects(others) = value else {
        return None;
    };
    matches!(comparison, ir::Comparison::Greater)
        .then(|| counted(others, defender).map(|second| Fact::More(first, second)))
        .flatten()
}

/// Whose graveyard the set of all its cards names.
fn graveyard(set: &ir::ObjectSet, defender: &dyn Fn(&ir::PlayerRef) -> bool) -> Option<Who> {
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players: ir::PlayerSet::One(player),
            },
        kind: ir::ObjectKind::Card | ir::ObjectKind::Any,
        filter: ir::ObjectFilter::Any,
    } = set
    else {
        return None;
    };
    defender(player).then_some(Who::Defender)
}

/// The permanents of one player: those of that player's part of the
/// battlefield, or those of the battlefield that the player controls.
fn counted(set: &ir::ObjectSet, defender: &dyn Fn(&ir::PlayerRef) -> bool) -> Option<Counted> {
    if let ir::ObjectSet::Union(sets) = set {
        return either(sets.iter().map(|set| counted(set, defender)));
    }
    let ir::ObjectSet::Zone {
        scope,
        kind: ir::ObjectKind::Permanent,
        filter,
    } = set
    else {
        return None;
    };
    let who = |player: &ir::PlayerRef| {
        if matches!(player, ir::PlayerRef::AbilityController) {
            Some(Who::You)
        } else if matches!(player, ir::PlayerRef::AttackingPlayer) {
            Some(Who::Attacker)
        } else {
            defender(player).then_some(Who::Defender)
        }
    };
    if let ir::ZoneScope::Players {
        zone: ir::EventZone::Battlefield,
        players: ir::PlayerSet::One(player),
    } = scope
    {
        return Some(Counted {
            who: who(player)?,
            filter: filter.clone(),
        });
    }
    let (ir::ZoneScope::Shared(ir::EventZone::Battlefield), ir::ObjectFilter::AllOf(parts)) =
        (scope, filter)
    else {
        return None;
    };
    let controllers = |part: &ir::ObjectFilter| {
        matches!(part, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(_)))
    };
    let mut named = parts.iter().filter(|part| controllers(part));
    let (Some(ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player))), None) =
        (named.next(), named.next())
    else {
        return None;
    };
    let mut rest: Vec<ir::ObjectFilter> = parts
        .iter()
        .filter(|part| !controllers(part))
        .cloned()
        .gather();
    let filter = if rest.len() == 1 {
        rest.pop()?
    } else {
        ir::ObjectFilter::AllOf(rest)
    };
    Some(Counted {
        who: who(player)?,
        filter,
    })
}

/// A comparison counts the same permanents for both players.
fn same(
    lowering: &mut Lowering,
    rule: PlayerCombatRule,
    first: &Counted,
    second: &Counted,
) -> Option<Program> {
    let one = program(lowering, rule, Some(&first.filter))?;
    let other = program(lowering, rule, Some(&second.filter))?;
    (one == other).then_some(one)
}

/// A rule that states a count and describes no permanent.
fn counted_program(rule: PlayerCombatRule, count: i64) -> Option<Program> {
    let mut scope = Scope::default();
    let number = scope.emitter.constant(count);
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::ByPlayer(rule),
        predicate: None,
        inputs: vec![number],
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    vizier_content_magic::decode_static_operation(&program)
        .is_ok()
        .then_some(program)
}

fn program(
    lowering: &mut Lowering,
    rule: PlayerCombatRule,
    counted: Option<&ir::ObjectFilter>,
) -> Option<Program> {
    let mut scope = Scope::default();
    let (predicate, inputs) = if let Some(counted) = counted {
        let lowered = lowering.trial(|lowering| {
            filter::lower_reading(lowering, &mut scope, Reads::default(), counted)
        })?;
        let words = lowered
            .inputs
            .iter()
            .all(|input| matches!(input, Input::Subtype(_)));
        if !words {
            return None;
        }
        let predicate = lowered.predicate?;
        let inputs =
            lowering.trial(|lowering| filter::registers(lowering, &mut scope, lowered.inputs))?;
        (Some(predicate), inputs)
    } else {
        (None, Vec::new())
    };
    scope.emitter.push(Operation::EmitProhibition {
        act: ProhibitedAct::ByPlayer(rule),
        predicate,
        inputs,
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    // The decoder holds what the engine can read.
    vizier_content_magic::decode_static_operation(&program)
        .is_ok()
        .then_some(program)
}
