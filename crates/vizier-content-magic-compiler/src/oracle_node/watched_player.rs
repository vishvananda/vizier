//! A created triggered ability that watches one player of its creator, as
//! "until the end of defending player's next turn, whenever they cast a
//! spell" does. The creation keeps that player, who stays the same whatever
//! becomes of the creator and its event (rules 603.7c and 608.2h). In the
//! created ability the player is the one who did what the event names.
//!
//! Work: one walk of the created body.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::visit::{VisitorMut, WalkMut};
use vizier_rules::{
    CaptureKind, CaptureSpec, DurationKind, DurationPlayer, DurationStep, Operation, Register,
    ValueType,
};

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::{objects, players};

/// The one player of the creator whose casts the event names.
#[derive(Clone)]
pub(super) struct WatchedPlayer(ir::PlayerRef);

/// "Defending player" of the creator is the one that its attacker attacks.
fn named(player: &ir::PlayerRef) -> ir::PlayerRef {
    if matches!(player, ir::PlayerRef::DefendingPlayer) {
        ir::PlayerRef::DefendingPlayerOf(Box::new(ir::ObjectRef::EventSubject))
    } else {
        player.clone()
    }
}

/// Take that player from the event, which then names any player. The creator's
/// controller is the created ability's own "you".
pub(super) fn take(event: &mut ir::EventSpec) -> Option<WatchedPlayer> {
    let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: watched,
        ..
    } = event
    else {
        return None;
    };
    let ir::PlayerSet::One(player) = watched else {
        return None;
    };
    let player = named(player);
    if !matches!(
        player,
        ir::PlayerRef::DefendingPlayerOf(_) | ir::PlayerRef::Target { .. }
    ) {
        return None;
    }
    *watched = ir::PlayerSet::All;
    Some(WatchedPlayer(player))
}

impl WatchedPlayer {
    /// A duration that ends with the next turn of this player.
    pub(super) fn duration(&self, duration: &ir::Duration) -> Option<DurationKind> {
        let (ir::Duration::UntilEndOfNextTurn(player) | ir::Duration::UntilNextTurn(player)) =
            duration
        else {
            return None;
        };
        if !players::same_player(&named(player), &self.0) {
            return None;
        }
        let player = DurationPlayer::PermittedPlayer;
        Some(if matches!(duration, ir::Duration::UntilNextTurn(_)) {
            DurationKind::UntilNextTurn { player }
        } else {
            DurationKind::UntilNextStep {
                player,
                step: DurationStep::Cleanup,
            }
        })
    }

    /// In the body the player is the one of the event.
    pub(super) fn bind(&self, body: &mut ir::Program) {
        body.walk_mut(&mut AsEventPlayer(&self.0));
    }

    /// Keep the player with the registration, and return the value kept.
    pub(super) fn capture(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        operation: &ir::Operation,
    ) -> Lowered<Register> {
        let tag = vizier_rules::SCHEDULED_REFERENCE_CAPTURE;
        if !scope.emitter.capture_available(tag) {
            let gap = NodeCapability::Engine("second value of a created trigger");
            return Err(lowering.refuse("Operation", operation, gap));
        }
        let player = lowering.field("players", |lowering| {
            players::lower_player(lowering, scope, &self.0)
        })?;
        let value = objects::as_target(scope, player);
        scope.emitter.capture(CaptureSpec {
            tag,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: tag,
            value,
        });
        Ok(value)
    }
}

struct AsEventPlayer<'a>(&'a ir::PlayerRef);

impl VisitorMut for AsEventPlayer<'_> {
    fn player_ref_end(&mut self, player: &mut ir::PlayerRef) {
        if players::same_player(&named(player), self.0) {
            *player = ir::PlayerRef::EventSubject;
        }
    }
}
