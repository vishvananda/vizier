//! An instruction of several target players: the players that are still legal
//! targets are gathered into one set in turn order (rule 608.2b), and the
//! instruction reads that set. A discard asks each of them in turn and then
//! moves all chosen cards at once (rules 101.4 and 701.9a). Work: players
//! times targets to gather, and one visit for each gathered player.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{GATHERED_DISCARDS_CAPTURE, GATHERED_PLAYERS_CAPTURE, Register, ValueType};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::flow::accepted_payment::{self, Taken};
use super::{players, receipt};

/// Whether `players` is a group of player targets of this ability.
pub(super) fn is_group(scope: &Scope, players: &ir::PlayerSet) -> bool {
    matches!(
        (players, scope.bindings.player_targets),
        (ir::PlayerSet::Targets(slot), Some((id, _, _))) if id == slot.0
    )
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
        scope.emitter.push(vizier_rules::Operation::Capture {
            capture_tag: set,
            value: item,
        });
    });
    Ok(receipt::load(scope, set, ValueType::PlayerSet))
}

/// Each player of the group discards `count` cards of their choice.
pub(super) fn discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    count: u16,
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
            NodeCapability::Engine("discard by a group of targets beside a wait"),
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
            lowered = accepted_payment::forced_discard(lowering, scope, item, (count, cards));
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
