//! The host of an attachment, where the ability does not name its type.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use super::super::context::{AbilityOrigin, Host, Lowered, Lowering};
use super::{PermanentType, lower_contributions};

/// A quoted ability names no type for the object that its holder is attached
/// to: the host of this face does not describe it.
pub(super) fn quoted_without_host(lowering: &Lowering, host: Option<PermanentType>) -> bool {
    host.is_none()
        && matches!(
            lowering.origin,
            AbilityOrigin::Granted | AbilityOrigin::Recipient
        )
}

/// An attachment that can be on a noncreature gives a keyword to whatever it
/// is on, and power and toughness only to a creature (rules 208.3 and
/// 303.4c). The two take a selector each.
pub(super) fn split_for_host(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    host: Option<PermanentType>,
) -> Option<Lowered<super::super::NodeAbility>> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected,
        changes,
    } = ability
    else {
        return None;
    };
    let attached = matches!(affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))) if matches!(source.as_ref(), ir::ObjectRef::Source));
    let noncreature = lowering.host.is_some_and(Host::admits_noncreature) && host.is_none()
        || quoted_without_host(lowering, host);
    if !attached || !noncreature {
        return None;
    }
    let pump = |change: &ir::Change| matches!(change, ir::Change::Pump { .. });
    let mixed = changes.iter().any(pump)
        && !changes.iter().all(pump)
        && changes.iter().all(|change| {
            pump(change)
                || matches!(change, ir::Change::GrantKeyword(word)
                    if !matches!(word, ir::Keyword::Protection(..) | ir::Keyword::Ward(..)))
        });
    if !mixed {
        return None;
    }
    let mut parts = Vec::new();
    for want in [true, false] {
        let half = ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: affected.clone(),
            changes: changes
                .iter()
                .filter(|change| pump(change) == want)
                .cloned()
                .gather(),
        };
        match lower_contributions(lowering, &half, host) {
            Ok(node) => parts.extend(
                super::super::group::printed_abilities(node)
                    .into_iter()
                    .map(|node| {
                        super::super::group::part(node, super::super::group::PartRole::Printed)
                    }),
            ),
            Err(refused) => return Some(Err(refused)),
        }
    }
    Some(Ok(super::super::group::printed_parts(parts)))
}
