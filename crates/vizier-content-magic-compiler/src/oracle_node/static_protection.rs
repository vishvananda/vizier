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
    if own_colors_ability(ability) {
        use vizier_content_magic::{HexproofFromQuality as Quality, ManaColor};
        let parts = [
            (ManaColor::White, Quality::White),
            (ManaColor::Blue, Quality::Blue),
            (ManaColor::Black, Quality::Black),
            (ManaColor::Red, Quality::Red),
            (ManaColor::Green, Quality::Green),
        ]
        .into_iter()
        .map(|(color, quality)| {
            let keyword = crate::GrantedKeyword::HexproofFrom(quality);
            let mut emitter = super::super::emit::Emitter::default();
            super::contributions(&mut emitter, None, &[keyword]);
            let mut colored = selector.clone();
            colored.color = Some(color);
            let node = super::selected_contribution(
                colored,
                emitter.finish(vizier_rules::ProgramKind::ContinuousContribution),
                vec![keyword],
                true,
            );
            group::part(NodeAbility::Static(node), PartRole::Printed)
        })
        .gather();
        return Ok(group::printed_parts(parts));
    }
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

// Only the authoritative recipient and quality shapes are admitted. The
// recipient selector remains on the contribution, outside its program.
fn own_colors_change(change: &ir::Change) -> bool {
    let ir::Change::GrantKeyword(ir::Keyword::HexproofFrom(quality)) = change else {
        return false;
    };
    matches!(
        quality.as_ref(),
        ir::Protection::Objects {
            kind: ir::ObjectKind::Any,
            filter: ir::ObjectFilter::SharesColorWith(ir::ObjectRef::Affected),
        }
    )
}

pub(super) fn own_colors_ability(ability: &ir::Ability) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::AllOf(filters),
            }),
        changes,
    } = ability
    else {
        return false;
    };
    let [
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ir::ObjectFilter::Not(excluded),
    ] = filters.as_slice()
    else {
        return false;
    };
    matches!(
        excluded.as_ref(),
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
    ) && matches!(changes.as_slice(), [change] if own_colors_change(change))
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

#[cfg(test)]
mod own_colors_tests {
    use super::*;
    use vizier_content_magic::{HexproofFromQuality as Quality, ManaColor};

    fn reading() -> ir::Ability {
        serde_json::from_value(serde_json::json!({
            "kind": "Static", "args": {
                "kind": "Ordinary",
                "affected": {"Objects": {"kind": "Zone", "args": {
                    "scope": {"Shared": "Battlefield"}, "kind": "Permanent",
                    "filter": {"kind": "AllOf", "args": [
                        {"kind": "CardType", "args": "Creature"},
                        {"kind": "ControlledBy", "args": {"kind": "One", "args": {"kind": "AbilityController"}}},
                        {"kind": "Not", "args": {"kind": "SameObject", "args": {"kind": "Source"}}}
                    ]}
                }}},
                "changes": [{"kind": "GrantKeyword", "args": {"kind": "HexproofFrom", "args": {
                    "Objects": {"kind": "Any", "filter": {"kind": "SharesColorWith", "args": {"kind": "Affected"}}}
                }}}]
            }
        })).unwrap()
    }

    #[test]
    fn authoritative_reading_keeps_selector_outside_keyword_program() {
        let ability = reading();
        assert!(own_colors_ability(&ability));
        let lowered = super::super::lower_static(&mut Lowering::default(), &ability, None).unwrap();
        let mut nodes = group::printed_abilities(lowered);
        assert_eq!(nodes.len(), 5);
        for (node, (color, quality)) in nodes.drain(..).zip([
            (ManaColor::White, Quality::White),
            (ManaColor::Blue, Quality::Blue),
            (ManaColor::Black, Quality::Black),
            (ManaColor::Red, Quality::Red),
            (ManaColor::Green, Quality::Green),
        ]) {
            let NodeAbility::Static(node) = node else {
                panic!("static grant")
            };
            let contribution = node.contribution.unwrap();
            assert_eq!(
                contribution.selector.permanent_types,
                [crate::PermanentType::Creature]
            );
            assert_eq!(
                contribution.selector.controller,
                crate::StaticControllerScope::SourceController
            );
            assert_eq!(
                contribution.selector.object_relation,
                StaticObjectRelation::OtherThanSource
            );
            assert_eq!(contribution.selector.color, Some(color));
            let keyword = crate::GrantedKeyword::HexproofFrom(quality);
            assert_eq!(contribution.keywords, [keyword]);
            assert!(node.program.parameters.is_empty());
            assert!(node.program.captures.is_empty());
            assert_eq!(
                crate::decode_static_operation(&node.program),
                Ok(crate::StaticOperation::GrantSelectedKeyword(keyword))
            );
        }
    }

    #[test]
    fn different_recipient_or_color_reference_is_not_admitted() {
        let mut json = serde_json::to_value(reading()).unwrap();
        json["args"]["changes"][0]["args"]["args"]["Objects"]["filter"]["args"]["kind"] =
            "Source".into();
        let different_quality: ir::Ability = serde_json::from_value(json).unwrap();
        assert!(!own_colors_ability(&different_quality));
        assert!(
            super::super::lower_static(&mut Lowering::default(), &different_quality, None).is_err()
        );

        let mut json = serde_json::to_value(reading()).unwrap();
        json["args"]["affected"]["Objects"]["args"]["filter"]["args"]
            .as_array_mut()
            .unwrap()
            .pop();
        let includes_source: ir::Ability = serde_json::from_value(json).unwrap();
        assert!(!own_colors_ability(&includes_source));
        assert!(
            super::super::lower_static(&mut Lowering::default(), &includes_source, None).is_err()
        );
    }

    #[test]
    fn printed_tam_compiles_with_selected_grant() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id": "096a878e-cff0-430a-90b5-031ecb9bfe1b",
            "name": "Tam, Mindful First-Year", "layout": "normal", "mana_cost": "{1}{G/U}",
            "type_line": "Legendary Creature — Gorgon Wizard", "power": "2", "toughness": "2",
            "oracle_text": "Each other creature you control has hexproof from each of its colors.\n{T}: Target creature you control becomes all colors until end of turn."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        for (color, quality) in [
            (ManaColor::White, Quality::White),
            (ManaColor::Blue, Quality::Blue),
            (ManaColor::Black, Quality::Black),
            (ManaColor::Red, Quality::Red),
            (ManaColor::Green, Quality::Green),
        ] {
            let keyword = crate::GrantedKeyword::HexproofFrom(quality);
            let grants: Vec<_> = card
                .abilities
                .iter()
                .filter(|ability| {
                    crate::decode_static_operation(&ability.program)
                        == Ok(crate::StaticOperation::GrantSelectedKeyword(keyword))
                })
                .collect();
            assert_eq!(grants.len(), 1);
            let selector = grants[0].static_selector.as_ref().unwrap();
            assert_eq!(selector.permanent_types, [crate::PermanentType::Creature]);
            assert_eq!(
                selector.controller,
                crate::StaticControllerScope::SourceController
            );
            assert_eq!(
                selector.object_relation,
                StaticObjectRelation::OtherThanSource
            );
            assert_eq!(selector.color, Some(color));
        }
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}
