//! Persistent keyword removal and its independent layer contributions.
use super::{Affected, Atoms, Change, NodeStatic, selected_contribution, selector};
use crate::{PermanentType, StaticObjectRelation, StaticPermanentEffect as Effect};

pub(super) fn combine(affected: Affected, changes: &[Change]) -> Option<NodeStatic> {
    let selector = match affected {
        Affected::Selector(selector) => *selector,
        Affected::Source => selector(
            Vec::new(),
            Atoms {
                relation: Some(StaticObjectRelation::Source),
                ..Atoms::default()
            },
        ),
        Affected::SourceSpell
        | Affected::CastSpell(_)
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures => return None,
    };
    // A leading removal has a dedicated single-contribution decoder.
    if (changes.len() > 1 && matches!(changes.first(), Some(Change::RemoveKeyword(_))))
        || changes.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    let mut effects = Vec::new();
    let mut keywords = Vec::new();
    let mut pump = false;
    for change in changes {
        match change {
            Change::Pump(power, toughness) if !pump => {
                if selector.attached_to_source()
                    && selector.permanent_types != [PermanentType::Creature]
                {
                    return None;
                }
                pump = true;
                effects.push(Effect::ModifyPowerToughness {
                    power: *power,
                    toughness: *toughness,
                });
            }
            Change::Keyword(keyword) => {
                keywords.push(*keyword);
                effects.push(Effect::GrantKeyword(*keyword));
            }
            Change::RemoveKeyword(keyword) => effects.push(Effect::RemoveKeyword(*keyword)),
            Change::Replace(_)
            | Change::Pump(..)
            | Change::CountPump(_)
            | Change::CountBase(_)
            | Change::ManaValueBase
            | Change::CounterBase(_)
            | Change::Colors(_)
            | Change::EntryLandType
            | Change::SecondLandType
            | Change::EntryColor
            | Change::Subtypes(_)
            | Change::Control(_)
            | Change::Gain(_)
            | Change::Rule(_)
            | Change::BlockedBy(_)
            | Change::Grant(_)
            | Change::ExemptProtection(_)
            | Change::ProtectionMulticolored
            | Change::Characteristic(_) => return None,
        }
    }
    let program =
        crate::compiler_static_selected::static_selected_permanent_effects_program(&effects);
    Some(selected_contribution(selector, program, keywords, false))
}

#[cfg(test)]
mod tests {
    use super::super::super::{CompilePath, context::Lowering, tests::probe_source};
    use oracle_ir_grammar::model::ir;
    use vizier_rules::{ContributionKind, Operation};

    #[test]
    fn static_removal_normal_compilation_and_metadata() {
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for (type_line, text, enchant, expected) in [
            (
                "Enchantment — Aura",
                "Enchant creature\nEnchanted creature has defender and loses flying.",
                true,
                vec![
                    ContributionKind::GrantKeyword,
                    ContributionKind::RemoveKeyword,
                ],
            ),
            (
                "Enchantment — Aura",
                "Enchant artifact or creature\nAs long as enchanted permanent is a creature, it gets -3/-0 and loses flying.",
                true,
                vec![
                    ContributionKind::ModifyPowerToughness,
                    ContributionKind::RemoveKeyword,
                ],
            ),
            (
                "Enchantment",
                "All creatures lose flying.",
                false,
                vec![ContributionKind::RemoveKeyword],
            ),
            (
                "Artifact — Equipment",
                "Equipped creature gets +10/+10 and loses flying.\nEquip {8}",
                false,
                vec![
                    ContributionKind::ModifyPowerToughness,
                    ContributionKind::RemoveKeyword,
                ],
            ),
        ] {
            let mut source = probe_source(type_line, text);
            if enchant {
                source.keywords = vec!["Enchant".into()];
            }
            if type_line.contains("Equipment") {
                source.keywords = vec!["Equip".into()];
            }
            let (path, result) = grammar.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
            let compiled = result.unwrap();
            let ability = compiled
                .abilities
                .iter()
                .find(|a| {
                    a.program.operations.iter().any(|op| {
                        matches!(
                            op,
                            Operation::EmitContribution {
                                kind: ContributionKind::RemoveKeyword,
                                ..
                            }
                        )
                    })
                })
                .unwrap();
            let kinds: Vec<_> = ability
                .program
                .operations
                .iter()
                .filter_map(|op| {
                    if let Operation::EmitContribution { kind, .. } = op {
                        Some(*kind)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(kinds, expected);
            assert!(ability.static_selector.is_some());
            assert!(!ability.keywords.contains(&crate::GrantedKeyword::Flying));
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }

    #[test]
    fn selected_keyword_removals_register_their_operands_without_keyword_cards() {
        use vizier_content_magic::{GrantedKeyword, StaticOperation, decode_static_operations};

        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let source = probe_source(
            "World Enchantment",
            "All creatures lose flying and islandwalk.",
        );
        let (path, compiled) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node);
        let compiled = compiled.unwrap();
        let removed = compiled
            .abilities
            .iter()
            .flat_map(|ability| decode_static_operations(&ability.program).unwrap_or_default())
            .filter_map(|operation| {
                if let StaticOperation::RemoveSelectedKeyword(keyword) = operation {
                    Some(keyword)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            removed,
            vec![GrantedKeyword::Flying, GrantedKeyword::Islandwalk]
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled.clone()], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert!(catalog.registries.keywords.id_for("Flying").is_some());
        assert!(catalog.registries.keywords.id_for("Islandwalk").is_some());

        // A real text-change operation can rename the landwalk operand. Its
        // registry vocabulary must still contain every possible destination.
        let mut shift = probe_source(
            "Instant",
            "Change the text of target spell or permanent by replacing all instances of one basic land type with another.",
        );
        shift.oracle_id = "00000000-0000-4000-8000-00000000f002".into();
        shift.name = "Land Shift Probe".into();
        let (path, shift) = grammar.compile_with_path(&shift, &rules);
        assert_eq!(path, CompilePath::Node);
        let cards = vec![compiled, shift.unwrap()];
        let linked = crate::ruleset_for_cards(&rules, &cards).unwrap();
        let catalog = crate::build_catalog(cards, &linked).unwrap();
        for land in vizier_content_magic::BasicLandType::ALL {
            assert!(
                catalog
                    .registries
                    .keywords
                    .id_for(land.landwalk_name())
                    .is_some()
            );
        }
    }

    #[test]
    fn static_removal_refuses_unknown_and_parameterized_operands() {
        for operand in [
            ir::Operand::Term {
                family: "CheckHasable".into(),
                form: "Unknown".into(),
                operands: vec![],
            },
            ir::Operand::Term {
                family: "CheckHasable".into(),
                form: "Flying".into(),
                operands: vec![ir::Operand::Term {
                    family: "Unknown".into(),
                    form: "Unknown".into(),
                    operands: vec![],
                }],
            },
        ] {
            assert!(
                super::super::lower_change(
                    &mut Lowering::default(),
                    &ir::Change::LosesAbility(Box::new(operand))
                )
                .is_err()
            );
        }
    }
}
