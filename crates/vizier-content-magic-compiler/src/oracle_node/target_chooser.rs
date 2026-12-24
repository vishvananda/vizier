//! "Of their choice", "of an opponent's choice": who chooses a target other
//! than the controller of the ability (rules 115.1, 601.2c and 603.3d).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering};
use crate::TargetChooser;

/// `None` is a chooser that the engine does not ask, or a target that it
/// cannot leave to another player. One target of one ability can be so
/// chosen.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    player: &ir::PlayerRef,
) -> Lowered<Option<TargetChooser>> {
    if target.distribute.is_some()
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || scope.opponent_target_chooser
    {
        return Ok(None);
    }
    let triggered = scope.resolution == Resolution::Triggered;
    let chooser = if an_opponent(player) {
        // The chosen opponent is the one that the filter names again only
        // in "a creature of an opponent's choice they control". A spell
        // that is being announced is not yet shown to another player.
        ((triggered || scope.resolution == Resolution::Activated)
            && (!names_an_opponent(&target.filter)
                || super::targets::chooser_controlled_creature(target).is_some()))
        .then_some(TargetChooser::OpponentChosenByAbilityController)
    } else if !triggered {
        None
    } else if matches!(player, ir::PlayerRef::EventSubject) {
        // The read makes the trigger store its player.
        super::players::lower_player(lowering, scope, player)?;
        Some(TargetChooser::EventPlayer)
    } else if matches!(player, ir::PlayerRef::DefendingPlayerOf(attacker)
        if matches!(attacker.as_ref(), ir::ObjectRef::Source))
    {
        Some(TargetChooser::DefendingPlayer)
    } else if let ir::PlayerRef::ControllerOf(object) = player
        && matches!(object.as_ref(), ir::ObjectRef::EventSubject)
        && !scope.subject_role.observes_spell()
    {
        super::object_refs::event_object(scope, object)
            .map(|_| TargetChooser::EventObjectController)
    } else {
        None
    };
    if chooser.is_some() {
        scope.opponent_target_chooser = true;
    }
    Ok(chooser)
}

fn an_opponent(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::OneOf(players)
        if matches!(players.as_ref(),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
}

/// Whether the filter says "an opponent" as one player, who must then be the
/// chooser.
fn names_an_opponent(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as F;
    let named = |players: &ir::PlayerSet| matches!(players, ir::PlayerSet::One(player) if an_opponent(player));
    if let F::ControlledBy(players) | F::OwnedBy(players) = filter {
        return named(players);
    }
    if let F::AllOf(members) | F::AnyOf(members) = filter {
        return members.iter().any(names_an_opponent);
    }
    if let F::Not(inner) = filter {
        return names_an_opponent(inner);
    }
    false
}
