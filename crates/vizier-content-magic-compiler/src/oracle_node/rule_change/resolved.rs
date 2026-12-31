//! The static rule that a resolving spell or ability states for players. The
//! reader of static rules states it; a resolving effect has no printed zones.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::Program;

use super::{offered_cost, player_static, prohibition};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};

pub(in crate::oracle_node) fn resolved(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    this_turn: bool,
) -> Lowered<Program> {
    // The count of one player's casts has its own reader.
    if let ir::PlayerRule::LimitPerTurn { .. } = rule
        && let Some(program) = crate::oracle_node::player_rule::spell_limit(
            players,
            &[ir::Change::PlayerRule(rule.clone())],
        )
    {
        return Ok(program);
    }
    if matches!(rule, ir::PlayerRule::DevotionBonus(_)) {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("temporary devotion increase"),
        ));
    }
    // Offers are read from the abilities of permanents only.
    if let ir::PlayerRule::SpellCost { modifier, .. } = rule
        && offered_cost::states_offer(modifier)
    {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("offered cost for a time"),
        ));
    }
    // So are the permissions to spend mana.
    if matches!(rule, ir::PlayerRule::SpendManaAs { .. }) {
        return Err(lowering.refuse(
            "PlayerRule",
            rule,
            NodeCapability::Engine("mana spending rule for a time"),
        ));
    }
    if let ir::PlayerRule::Visibility {
        objects,
        audience: ir::VisibilityAudience::AffectedPlayer,
    } = rule
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    {
        return crate::oracle_node::library_access::timed_look(lowering, objects);
    }
    let zones = lowering.zones.take();
    if matches!(rule, ir::PlayerRule::PlayPermission { .. }) {
        let program =
            crate::oracle_node::library_access::timed_permission(lowering, rule, this_turn);
        lowering.zones = zones;
        return program;
    }
    // A prohibition of one act reads its filter here. Some static forms of
    // the same rule are rules of a permanent, which a resolution cannot keep.
    let act = if let ir::PlayerRule::Prohibit(action) = rule {
        prohibition::player_act(lowering, players, rule, action)
    } else {
        Ok(None)
    };
    let program = act.and_then(|act| match act {
        Some(program) => Ok(program),
        None => player_static(lowering, players, rule),
    });
    lowering.zones = zones;
    program
}
