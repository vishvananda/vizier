//! An instruction of several target players: the players that are still legal
//! targets are gathered into one set in turn order (rule 608.2b), and the
//! instruction reads that set. A discard asks each of them in turn and then
//! moves all chosen cards at once (rules 101.4 and 701.9a). Work: players
//! times targets to gather, and one visit for each gathered player.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, GATHERED_DISCARDS_CAPTURE, GATHERED_OBJECTS_CAPTURE, GATHERED_PLAYERS_CAPTURE,
    Operation, Register, SelectorKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::each_player_choice::Bound;
use super::flow::accepted_payment::{self, Taken};
use super::{objects, players, receipt};

/// Whether `players` is a group of player targets of this ability.
pub(super) fn is_group(scope: &Scope, players: &ir::PlayerSet) -> bool {
    matches!(
        (players, scope.bindings.player_targets),
        (ir::PlayerSet::Targets(slot), Some((id, _, _))) if id == slot.0
    )
}

/// Whether `players` are those who pass a printed test: "each player who
/// can't", or the players that an earlier instruction affected. They are no
/// fixed group of the game, so they are gathered too.
pub(super) fn is_tested(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::Matching { .. }
            | ir::PlayerSet::DamagedBy(..)
            | ir::PlayerSet::GainedLifeBy(..)
    ) || matches!(
        players,
        ir::PlayerSet::Intersection(parts)
            if parts.iter().any(|part| matches!(part, ir::PlayerSet::Matching { .. }))
    )
}

/// "Each player who ...": the players are found by a test of each one. "Your
/// team" is such a set too, but a predicate already has it.
fn tested_one_by_one(players: &ir::PlayerSet) -> bool {
    matches!(players, ir::PlayerSet::Matching { .. }) && !super::filter::is_your_team(players)
}

/// The register of the legal players of the group `players`.
pub(super) fn gather(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Lowered<Register> {
    let Some(set) = receipt::gathered_set(scope, GATHERED_PLAYERS_CAPTURE, ValueType::PlayerSet)
    else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let visited = players::visited_players(lowering, scope, players)?;
    players::each_player(scope, visited, players::Timing::TurnOrder, |scope, item| {
        scope.emitter.push(Operation::Capture {
            capture_tag: set,
            value: item,
        });
    });
    Ok(receipt::load(scope, set, ValueType::PlayerSet))
}

/// The permanents that the players of a target group, or the players that pass
/// a test, control: "creatures those players control". No predicate has a set
/// of controllers, so the other terms select once and each gathered player
/// adds their own. Work: players times the selected permanents.
pub(super) fn controlled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Option<Lowered<objects::Objects>> {
    let ir::ObjectSet::Zone {
        scope: zone @ ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects
    else {
        return None;
    };
    let (controllers, rest): (Vec<_>, Vec<_>) = parts.iter().partition(|part| {
        matches!(part, ir::ObjectFilter::ControlledBy(players)
                if is_group(scope, players) || tested_one_by_one(players))
    });
    let [ir::ObjectFilter::ControlledBy(players)] = controllers.as_slice() else {
        return None;
    };
    let rest = ir::ObjectSet::Zone {
        scope: zone.clone(),
        kind: kind.clone(),
        filter: ir::ObjectFilter::AllOf(rest.into_iter().cloned().collect()),
    };
    Some(gathered_controlled(lowering, scope, players, &rest))
}

fn gathered_controlled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    rest: &ir::ObjectSet,
) -> Lowered<objects::Objects> {
    let objects::Objects::Set(all, maximum) = objects::lower_objects(lowering, scope, rest)? else {
        return Err(lowering.refuse(
            "ObjectSet",
            rest,
            NodeCapability::Engine("union with a set of one object"),
        ));
    };
    let group = gather(lowering, scope, players)?;
    let Some(set) = receipt::gathered_set(scope, GATHERED_OBJECTS_CAPTURE, ValueType::ObjectSet)
    else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    players::each_player_with_order(
        scope,
        players::Visited::gathered(),
        players::Timing::TurnOrder,
        Some(group),
        |scope, item| {
            let own = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: own,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![all, item],
                maximum,
            });
            scope.emitter.push(Operation::Capture {
                capture_tag: set,
                value: own,
            });
        },
    );
    let out = receipt::load(scope, set, ValueType::ObjectSet);
    Ok(objects::Objects::Set(out, maximum))
}

/// Each player of the group, or each tested player, discards `count` cards
/// of their choice.
pub(super) fn discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    count: Bound,
) -> Lowered<()> {
    let waits = matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || scope.spell_mode
        || scope.triggered_mode;
    if !waits || scope.loop_player.is_some() || scope.optional_resolution || scope.payment.is_some()
    {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("discard by a gathered set of players beside a wait"),
        ));
    }
    let Some(cards) = receipt::gathered_set(scope, GATHERED_DISCARDS_CAPTURE, ValueType::ObjectSet)
    else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine(receipt::GATHERED_SETS_SPENT),
        ));
    };
    let set = gather(lowering, scope, players)?;
    let mut lowered = Ok(());
    players::each_player_with_order(
        scope,
        players::Visited::gathered(),
        players::Timing::TurnOrder,
        Some(set),
        |scope, item| {
            lowered = match count {
                Bound::Fixed(count) => {
                    accepted_payment::forced_discard(lowering, scope, item, (count, cards))
                }
                Bound::Read(count) => {
                    accepted_payment::counted_discard(lowering, scope, item, (count, cards))
                }
            };
        },
    );
    lowered?;
    accepted_payment::take_gathered(
        scope,
        Taken {
            sacrifices: None,
            discards: Some(cards),
        },
    );
    Ok(())
}
