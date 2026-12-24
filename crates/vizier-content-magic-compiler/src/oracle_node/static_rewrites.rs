//! Static abilities that lower as another ability, or as two, that state
//! the same.
use oracle_ir_grammar::model::ir;

use crate::PermanentType;
use crate::oracle_node::NodeAbility;
use crate::oracle_node::context::{Lowered, Lowering};

/// "Creatures with power less than this creature's power can't block
/// creatures you control" is "creatures you control can't be blocked by
/// them" (rule 509.1b), where each pair reads the power of the source.
pub(super) fn attacker_side(ability: &ir::Ability) -> Option<ir::Ability> {
    let ir::Ability::Static {
        kind,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope,
                kind: ir::ObjectKind::Permanent,
                filter: blockers,
            }),
        changes,
    } = ability
    else {
        return None;
    };
    let [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Block(attackers)))] =
        changes.as_slice()
    else {
        return None;
    };
    if !crate::oracle_node::filter::creature_power_below_source(blockers) {
        return None;
    }
    Some(ir::Ability::Static {
        kind: kind.clone(),
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: scope.clone(),
            kind: ir::ObjectKind::Permanent,
            filter: attackers.clone(),
        }),
        changes: vec![ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::BeBlocked(blockers.clone()),
        ))],
    })
}

/// A gain that states a spending permission is the gain and the permission.
pub(super) fn spending(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    host: Option<PermanentType>,
) -> Option<Lowered<NodeAbility>> {
    let ir::Ability::Static {
        kind,
        affected,
        changes,
    } = ability
    else {
        return None;
    };
    let [change] = changes.as_slice() else {
        return None;
    };
    if !matches!(
        affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        return None;
    }
    let (plain, permission) = crate::oracle_node::acquired::spending(change)?;
    let gain = ir::Ability::Static {
        kind: kind.clone(),
        affected: affected.clone(),
        changes: vec![plain],
    };
    Some(with_permission(lowering, &gain, permission, host))
}

fn with_permission(
    lowering: &mut Lowering,
    gain: &ir::Ability,
    permission: vizier_rules::Program,
    host: Option<PermanentType>,
) -> Lowered<NodeAbility> {
    use crate::gather::Gather as _;
    use crate::oracle_node::group::{PartRole, part, printed_abilities, printed_parts};
    let gain = super::lower_contributions(lowering, gain, host)?;
    let permission = crate::oracle_node::library_access::restriction(permission);
    Ok(printed_parts(
        printed_abilities(gain)
            .into_iter()
            .chain([permission])
            .map(|node| part(node, PartRole::Printed))
            .gather(),
    ))
}
