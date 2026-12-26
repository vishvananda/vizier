//! A ban on attacking a described set of players, of the object that has the
//! ability (rule 508.1c). Each set is read at the declaration.
use super::{Rule, ir};

/// "Its owner" and "a player it has already attacked this turn" name the
/// object with the ability. The rule of another object has no reading here.
pub(super) fn of_source(defenders: &ir::AttackDefenders) -> Option<Rule> {
    if matches!(
        defenders,
        ir::AttackDefenders::PlayersAndPlaneswalkers(ir::PlayerSet::One(
            ir::PlayerRef::OwnerOf(owned)
        )) if matches!(owned.as_ref(), ir::ObjectRef::Source)
    ) {
        return Some(Rule::CantAttackOwnerOrPlaneswalkers);
    }
    let ir::AttackDefenders::Players(players) = defenders else {
        return None;
    };
    if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::OwnerOf(owned))
            if matches!(owned.as_ref(), ir::ObjectRef::Source)
    ) {
        return Some(Rule::CantAttackOwner);
    }
    let ir::PlayerSet::Matching { binding, condition } = players else {
        return None;
    };
    let ir::Condition::PlayerDid {
        player: ir::PlayerRef::Bound(player),
        event,
        window: ir::ObjectWindow::ThisTurn,
    } = condition.as_ref()
    else {
        return None;
    };
    let ir::PlayerHistory::AttackedBy(attacker) = event else {
        return None;
    };
    (player.0 == binding.0
        && matches!(
            attacker.as_ref(),
            ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
        ))
    .then_some(Rule::CantAttackPlayerItAttacked)
}
