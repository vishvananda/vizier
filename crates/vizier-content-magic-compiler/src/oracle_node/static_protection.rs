//! Protection that a static ability gives its recipients. Each quality is
//! a static ability of its own (rule 702.16g); the other changes of the
//! printed line share one.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;

use super::super::context::{Lowered, Lowering, PathStep};
use super::super::group::{self, NodePart, PartRole};
use super::super::{NodeAbility, keyword};
use super::{
    Affected, Atoms, Change, StaticObjectRelation, combine, composition, group_rule, lower_change,
};
use crate::StaticPermanentSelector;

#[path = "static_protection_kept.rs"]
mod kept;

enum Item {
    Protection(Vec<NodePart>),
    Other(Change),
}

/// The quality of a protection grant that keyword lowering states for a
/// selector. Multicolored on an attached creature has its own contribution.
pub(super) fn protection_quality(change: &ir::Change) -> Option<&ir::Protection> {
    if let ir::Change::GrantKeyword(word) = change {
        keyword::color_protection(word)
            .or_else(|| {
                keyword::granted_quality(word)
                    .filter(|quality| !keyword::multicolored_protection(quality))
            })
            .or_else(|| keyword::chosen_color_quality(word))
    } else {
        None
    }
}

/// The parts of a static ability that gives protection to the
/// permanents `selector` matches. The selector stays live (rule 611.3).
pub(super) fn finish(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    selector: &StaticPermanentSelector,
    changes: &[ir::Change],
) -> Lowered<NodeAbility> {
    let (others, protections) = split(lowering, selector, changes)?;
    let mut nodes = Vec::new();
    if let Some(steps) = group_rule::plan(selector, &others) {
        nodes = group_rule::contributions(lowering, ability, selector, steps)?;
    } else if !others.is_empty() {
        nodes.push(combine(
            lowering,
            ability,
            Affected::Selector(Box::new(selector.clone())),
            &others,
        )?);
    }
    let mut parts: Vec<_> = nodes
        .into_iter()
        .map(|node| group::part(NodeAbility::Static(node), PartRole::Printed))
        .gather();
    parts.extend(protections);
    Ok(group::printed_parts(parts))
}

/// Whether the changes give a protection with an exception that no one
/// effect holds: any but an Aura that keeps itself on its creature against a
/// color.
pub(super) fn excepting(changes: &[ir::Change], chosen_color: bool) -> bool {
    changes.iter().any(kept::excepts)
        && changes.iter().all(|change| {
            let ir::Change::GrantAbility(granted) = change else {
                return true;
            };
            kept::excepts(change)
                && (changes.len() > 1
                    || super::super::vocabulary::protection_except_source(granted, chosen_color)
                        .is_none())
        })
}

/// Whether the changes give the source protection and grant no quoted ability.
pub(super) fn of_source(changes: &[ir::Change]) -> bool {
    changes
        .iter()
        .any(|change| protection_quality(change).is_some())
        && !changes
            .iter()
            .any(|change| matches!(change, ir::Change::GrantAbility(..)))
}

/// The same for the source itself, whose other changes keep their own owner.
/// Each quality is a contribution that selects the source, so a condition or a
/// second change can stand beside the protection.
pub(super) fn finish_source(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    changes: &[ir::Change],
) -> Lowered<NodeAbility> {
    let source = super::selector(
        Vec::new(),
        Atoms {
            relation: Some(StaticObjectRelation::Source),
            ..Atoms::default()
        },
    );
    let (others, protections) = split(lowering, &source, changes)?;
    let mut parts = Vec::new();
    if !others.is_empty() {
        let others = composition::finish(lowering, ability, Affected::Source, others)?;
        parts.extend(
            group::printed_abilities(others)
                .into_iter()
                .map(|node| group::part(node, PartRole::Printed)),
        );
    }
    parts.extend(protections);
    Ok(group::printed_parts(parts))
}

/// The changes that are not protection, and the parts of each quality.
fn split(
    lowering: &mut Lowering,
    selector: &StaticPermanentSelector,
    changes: &[ir::Change],
) -> Lowered<(Vec<Change>, Vec<NodePart>)> {
    let lowered = lowering.each("changes", changes, |lowering, change| {
        if let ir::Change::GrantAbility(granted) = change
            && kept::excepts(change)
        {
            lowering
                .field("GrantAbility", |lowering| {
                    kept::parts(lowering, selector, granted)
                })
                .map(Item::Protection)
        } else if let Some(quality) = protection_quality(change) {
            lowering
                .field("GrantKeyword", |lowering| {
                    lowering.field("Protection", |lowering| {
                        keyword::protection(lowering, quality, Some(selector))
                    })
                })
                .map(Item::Protection)
        } else {
            lower_change(lowering, change).map(Item::Other)
        }
    })?;
    let mut others = Vec::new();
    let mut protections = Vec::new();
    for item in lowered {
        match item {
            Item::Protection(parts) => protections.extend(parts),
            Item::Other(change) => others.push(change),
        }
    }
    Ok((others, protections))
}

/// "Enchanted creature gets +1/+1 and has protection from white". Each
/// protection quality grants a separate static ability (rule 702.16g). The
/// Aura supplies the same live recipient to the pump and each grant.
pub(super) fn attached(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    selector: &crate::StaticPermanentSelector,
    (prefix, quality): (&[ir::Change], &ir::Protection),
) -> Lowered<NodeAbility> {
    let mut parts = lowering.each("changes", prefix, |lowering, change| {
        let change = lower_change(lowering, change)?;
        let pump = combine(
            lowering,
            ability,
            Affected::Selector(Box::new(selector.clone())),
            &[change],
        )?;
        Ok(group::part(NodeAbility::Static(pump), PartRole::Printed))
    })?;
    let grants = lowering.field("changes", |lowering| {
        lowering.at(PathStep::Index(prefix.len()), |lowering| {
            lowering.field("GrantKeyword", |lowering| {
                lowering.field("Protection", |lowering| {
                    keyword::protection(lowering, quality, Some(selector))
                })
            })
        })
    })?;
    parts.extend(grants);
    Ok(group::printed_parts(parts))
}
