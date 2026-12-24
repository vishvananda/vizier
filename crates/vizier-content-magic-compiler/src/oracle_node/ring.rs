//! "The Ring tempts you" (rules 701.54a-d).
//!
//! The controller first chooses a creature that they control, with the choice
//! that the players-selection action owns. One engine action then does the
//! rest: the emblem, the count, the designation and the event. A player who
//! controls no creature is not asked, and the Ring still tempts them.
//!
//! The emblem's abilities are ordinary compiled abilities. `ring_emblem.rs`
//! builds them.
//!
//! Work: a constant number of operations, and one selection over the
//! creatures of the controller, at most the bounded item limit.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{ActionKind, ChoosingPlayers, MAXIMUM_BOUNDED_ITEMS};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{each_player_choice, keyword_action, objects, operation};

pub(super) fn tempt(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Operation,
    actor: &ir::PlayerSet,
) -> Lowered<()> {
    keyword_action::controller_acts(lowering, node, actor)?;
    // The choice is one `PlayersObjectSelection` of the body.
    if each_player_choice::holds_joint_choice(scope) {
        return Err(lowering.refuse(
            "Operation",
            node,
            NodeCapability::Engine("two choices of creatures in one body"),
        ));
    }
    let creatures = ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(vec![
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]),
    };
    let candidates = match objects::lower_objects(lowering, scope, &creatures)? {
        objects::Objects::Set(register, _) => register,
        objects::Objects::One(_) => {
            return Err(lowering.refuse("Operation", node, NodeCapability::Slot("creature set")));
        }
    };
    let player = scope.controller();
    let (chosen, _) = each_player_choice::select_by_players(
        scope,
        player,
        ChoosingPlayers::All,
        candidates,
        false,
        (1, 1),
    );
    operation::apply(
        scope,
        ActionKind::RingTemptation,
        vec![player, chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}
