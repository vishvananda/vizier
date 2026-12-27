//! CR 714.2. Each number supplies a separate chapter event. The normal
//! trigger owner lowers the announcement, effects and bindings.

use super::context::{Lowered, Lowering, NodeCapability};
use super::frame::{self, NodeAbility};
use super::group::{self, GroupKind, NodeGroup, PartRole};
use crate::TriggerEventKind;
use oracle_ir_grammar::model::ir;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Scope {
    #[default]
    Ordinary,
    Chapter,
    ReadAhead(u32),
}

fn underlying(mut ability: &ir::Ability) -> &ir::Ability {
    while let ir::Ability::WithPresentation { ability: child, .. } = ability {
        ability = child;
    }
    ability
}

/// CR 714.2d and 702.155b. Only the printed declaration consults the
/// chapter numbers on this face. The chapter owner checks the bodies.
pub(super) fn scope(ability: &ir::Ability, card: &[ir::Ability]) -> Scope {
    if !matches!(
        underlying(ability),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::ReadAhead,
            ..
        }
    ) {
        return Scope::Ordinary;
    }
    let mut groups = card.iter().filter_map(|sibling| {
        if let ir::Ability::Saga { chapters } = underlying(sibling) {
            Some(chapters)
        } else {
            None
        }
    });
    let Some(chapters) = groups.next() else {
        return Scope::Ordinary;
    };
    if groups.next().is_some() || chapters.is_empty() || chapters.len() > 10 {
        return Scope::Ordinary;
    }
    let mut seen = 0_u32;
    for chapter in chapters {
        let ir::Ability::Triggered {
            event: ir::EventSpec::SagaChapter(number @ 1..=10),
            ..
        } = underlying(chapter)
        else {
            return Scope::Ordinary;
        };
        let bit = 1 << (number - 1);
        if seen & bit != 0 {
            return Scope::Ordinary;
        }
        seen |= bit;
    }
    Scope::ReadAhead(u32::BITS - seen.leading_zeros())
}

pub(super) fn read_ahead(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    parameters: super::mechanic::Parameters<'_>,
) -> Lowered<NodeAbility> {
    let scope = lowering.saga;
    let mut invalid = || {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("read ahead outside the Saga that prints its chapters"),
        )
    };
    let Scope::ReadAhead(last) = scope else {
        return Err(invalid());
    };
    let program = vizier_content_magic::read_ahead::choice(last)
        .filter(|_| parameters.is_empty())
        .and_then(|choice| {
            crate::compiler_stored_integer::lower_entry(choice.slot, choice.minimum, choice.maximum)
        })
        .ok_or_else(invalid)?;
    let entry = NodeAbility::Replacement(super::replacement::NodeReplacement {
        program,
        counter_keyword: None,
        entry_subtype: None,
        tokens: Vec::new(),
    });
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Mechanic,
        keyword: "Read ahead",
        listed: false,
        parts: vec![group::part(entry, PartRole::Printed)],
        declaration: None,
        catalog: None,
    })))
}

pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    chapters: &[ir::Ability],
) -> Lowered<NodeAbility> {
    if lowering.saga != Scope::Ordinary || chapters.is_empty() || chapters.len() > 10 {
        return Err(lowering.refuse("Ability", ability, NodeCapability::Slot("chapter group")));
    }
    let mut seen = 0_u32;
    let parts = lowering.each("chapters", chapters, |lowering, chapter| {
        lowering.saga = Scope::Chapter;
        if let ir::Ability::Triggered {
            event: ir::EventSpec::SagaChapter(number),
            ..
        } = underlying(chapter)
        {
            lowering.quotes.chapter = Some(*number);
        }
        let result = frame::lower_ability(lowering, chapter);
        lowering.quotes.chapter = None;
        lowering.saga = Scope::Ordinary;
        let lowered = result?;
        let invalid = |lowering: &mut Lowering| {
            lowering.refuse(
                "Ability",
                chapter,
                NodeCapability::Slot("numbered chapter trigger"),
            )
        };
        let NodeAbility::Triggered(triggered) = &lowered else {
            return Err(invalid(lowering));
        };
        let TriggerEventKind::SagaChapter(number) = triggered.trigger.spec.event else {
            return Err(invalid(lowering));
        };
        let bit = 1 << (number - 1);
        if seen & bit != 0
            || !triggered.trigger.alternatives.is_empty()
            || !triggered.trigger.spec.additional_events.is_empty()
            || triggered.trigger.captures.is_some()
            || triggered.zones.is_some()
        {
            return Err(invalid(lowering));
        }
        seen |= bit;
        Ok(group::part(lowered, PartRole::Printed))
    })?;
    Ok(NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Chapters,
        keyword: "",
        listed: false,
        parts,
        declaration: None,
        catalog: None,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oracle_node::CompilePath;

    fn chapter(number: u32) -> ir::Ability {
        ir::Ability::Triggered {
            event: ir::EventSpec::SagaChapter(number),
            intervening_if: None,
            limits: ir::TriggerLimits::default(),
            announcement: ir::Announcement {
                targets: Vec::new(),
                modes: None,
            },
            body: ir::Program {
                instructions: vec![ir::Instruction::Effect {
                    result: ir::ResultId(0),
                    operation: ir::Operation::Draw {
                        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        amount: ir::Expr::Constant(1),
                    },
                }],
            },
            resolution_exception: None,
        }
    }

    #[test]
    fn read_ahead_requires_one_group_and_uses_the_greatest_chapter() {
        let mut keyword = ir::Ability::Mechanic {
            mechanic: ir::Mechanic::ReadAhead,
            cost: None,
            amount: None,
            filter: None,
        };
        let group = ir::Ability::Saga {
            chapters: vec![chapter(1), chapter(4)],
        };
        let node =
            crate::oracle_node::lower(0, &keyword, &[keyword.clone(), group.clone()]).unwrap();
        let NodeAbility::Group(keyword_group) = node else {
            panic!("expected a mechanic")
        };
        let NodeAbility::Replacement(entry) = &keyword_group.parts[0].ability else {
            panic!("expected entry procedure")
        };
        assert_eq!(
            vizier_content_magic::read_ahead::decode(&entry.program).unwrap(),
            vizier_content_magic::read_ahead::choice(4)
        );
        for invalid in [
            vec![],
            vec![group.clone(), group.clone()],
            vec![ir::Ability::Saga {
                chapters: vec![chapter(0)],
            }],
            vec![ir::Ability::Saga {
                chapters: vec![chapter(1), chapter(1)],
            }],
            vec![ir::Ability::Saga {
                chapters: vec![chapter(11)],
            }],
        ] {
            assert!(crate::oracle_node::lower(0, &keyword, &invalid).is_err());
        }
        if let ir::Ability::Mechanic { amount, .. } = &mut keyword {
            *amount = Some(ir::Expr::Constant(1));
        }
        assert!(crate::oracle_node::lower(0, &keyword, &[group]).is_err());
    }

    #[test]
    fn read_ahead_and_its_chapters_compile_on_the_node_path() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000a715",
            "name":"Forward Chronicle", "layout":"saga", "mana_cost":"{1}{W}",
            "type_line":"Enchantment — Saga", "keywords":["Read Ahead"],
            "oracle_text":"Read ahead\nI, II — You gain 1 life.\nIII — Create a 1/1 white Soldier creature token."
        })).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        assert_eq!(card.abilities.len(), 3);
        let entry = &card.abilities[0];
        assert!(entry.spec.effects.is_empty());
        assert_eq!(entry.source, "Read ahead");
        assert_eq!(
            vizier_content_magic::read_ahead::decode(&entry.program).unwrap(),
            vizier_content_magic::read_ahead::choice(3)
        );
    }

    #[test]
    fn saga_chapter_requires_a_bounded_unique_event_and_its_own_frame() {
        let mut lowering = Lowering::default();
        let saga = ir::Ability::Saga {
            chapters: vec![chapter(1), chapter(10)],
        };
        assert!(frame::lower_ability(&mut lowering, &saga).is_ok());
        assert!(frame::lower_ability(&mut lowering, &chapter(1)).is_err());
        for chapters in [
            vec![],
            vec![chapter(0)],
            vec![chapter(11)],
            vec![chapter(1), chapter(1)],
        ] {
            let invalid = ir::Ability::Saga { chapters };
            let mut lowering = Lowering::default();
            assert!(frame::lower_ability(&mut lowering, &invalid).is_err());
            assert_eq!(lowering.saga, Scope::Ordinary);
            assert!(!lowering.into_refusals().is_empty());
        }
    }

    #[test]
    fn five_chapter_numbers_on_one_line_pass_the_catalog_admission() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let source = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-00000000a716",
            "name":"Long Chronicle", "layout":"saga", "mana_cost":"{1}{B}",
            "type_line":"Enchantment — Saga",
            "oracle_text":"(As this Saga enters and after your draw step, add a lore counter. Sacrifice after VI.)\nI — Create a Treasure token.\nII, III, IV, V, VI — Create a token that's a copy of target non-Saga token you control."
        })).unwrap();
        let (path, card) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{card:?}");
        let card = card.unwrap();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn saga_chapters_keep_equal_programs_on_separate_lines_distinct() {
        let rules = crate::default_ruleset().unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        for (text, numbers) in [
            (
                "I, II — You gain 1 life.\nIII — Draw a card.",
                vec![vec![1, 2], vec![3]],
            ),
            (
                "I — You gain 1 life.\nII — You gain 1 life.\nIII — Draw a card.",
                vec![vec![1], vec![2], vec![3]],
            ),
        ] {
            let source = serde_json::from_value(serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000a714",
                "name":"Chronicle", "layout":"saga", "mana_cost":"{1}{W}",
                "type_line":"Enchantment — Saga",
                "oracle_text":format!("(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\n{text}")
            })).unwrap();
            let (path, card) = compiler.compile_with_path(&source, &rules);
            assert_eq!(path, CompilePath::Node, "{text}: {card:?}");
            let card = card.unwrap();
            assert_eq!(card.abilities.len(), numbers.len());
            for (i, (ability, events)) in card.abilities.iter().zip(numbers).enumerate() {
                assert_eq!(usize::try_from(ability.ordinal).unwrap(), i);
                assert_eq!(ability.source, text.lines().nth(i).unwrap());
                assert_eq!(
                    ability.program.kind,
                    vizier_rules::ProgramKind::TriggerResolution
                );
                assert!(ability.spec.effects.is_empty());
                let spec = ability.spec.trigger.as_ref().unwrap();
                assert_eq!(
                    std::iter::once(spec.event)
                        .chain(spec.additional_events.iter().copied())
                        .collect::<Vec<_>>(),
                    events
                        .into_iter()
                        .map(TriggerEventKind::SagaChapter)
                        .collect::<Vec<_>>()
                );
            }
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        }
    }
}
