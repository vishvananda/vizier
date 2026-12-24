//! Face ownership survives card assembly, including keyword-only faces.
use super::CompilePath;
use crate::{CardSource, CatalogRulesTextPolicy, OracleGrammarCompiler};

/// A printed sentence that no card pack can hold yet.
const UNSUPPORTED: &str = "Buyback costs cost {2} less.";

/// The card is refused for that sentence and for no other reason.
fn refused_for_the_unsupported_sentence(source: &CardSource) {
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(source, &rules);
    assert!(result.is_err(), "{path:?}");
    let audits = compiler.audit_nodes(source).unwrap();
    let refusals = audits
        .iter()
        .flat_map(|audit| &audit.refusals)
        .map(|refusal| &refusal.capability)
        .collect::<Vec<_>>();
    assert_eq!(
        refusals,
        [&super::NodeCapability::Engine(
            "no cost change reads which keyword cost a spell is cast with"
        )]
    );
}

fn printed(set: &str, id: &str) -> CardSource {
    serde_json::from_str(set.lines().find(|row| row.contains(id)).unwrap()).unwrap()
}

fn traveler() -> CardSource {
    printed(
        include_str!("../../../../fixtures/cards/sets/MID/candidates.jsonl"),
        "10be1b27-bc9f-4c6e-ac85-f1fa8b2a34d6",
    )
}

#[test]
fn each_face_owns_its_printed_keywords_and_program_ordinals() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (source, programs, keywords) in [
        (
            traveler(),
            vec![],
            vec![
                (0, "Menace"),
                (0, "Daybound"),
                (1, "Menace"),
                (1, "Nightbound"),
            ],
        ),
        (
            printed(
                include_str!("../../../../fixtures/cards/sets/ELD/candidates.jsonl"),
                "04fbb7aa-0dd4-4ac6-837d-822227fb6356",
            ),
            vec![(1, 0)],
            vec![(0, "Flying")],
        ),
        (
            printed(
                include_str!("../../../../fixtures/cards/sets/ZNR/candidates.jsonl"),
                "144119bc-7fd1-45c5-9e29-f742e7c255ac",
            ),
            vec![(0, 0), (1, 0)],
            vec![],
        ),
        (
            printed(
                include_str!("../../../../fixtures/cards/sets/GRN/candidates.jsonl"),
                "12f252b1-d3da-43af-ab31-0c8a6807c3c4",
            ),
            vec![(0, 0), (1, 0)],
            vec![],
        ),
    ] {
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{}", source.name);
        let node = result.unwrap();
        let matched = compiler.compile(&source, &rules).unwrap();
        assert_eq!(node.declared_keywords(), keywords, "{}", source.name);
        let locations = node
            .abilities
            .iter()
            .map(|ability| (ability.face_index, ability.ordinal))
            .collect::<Vec<_>>();
        assert_eq!(locations, programs);
        assert_eq!(matched.abilities.len(), node.abilities.len());
        if source.layout == "modal_dfc" {
            for (ability, old) in node.abilities.iter().zip(&matched.abilities) {
                assert_eq!(ability.program, old.program);
            }
        }
        let catalog = |card| {
            crate::compile_catalog(
                &rules,
                vec![card],
                None,
                CatalogRulesTextPolicy::RequireComplete,
            )
            .unwrap()
            .catalog
        };
        let node = catalog(node);
        let matched = catalog(matched);
        let card = &node.cards[0];
        assert_eq!(card.faces.len(), matched.cards[0].faces.len());
        for (index, &id) in card.faces.iter().take(2).enumerate() {
            let face = node.face(id).unwrap();
            let other = matched.face(matched.cards[0].faces[index]).unwrap();
            assert_eq!(face.keywords, other.keywords, "{}", source.name);
            assert_eq!(
                face.keyword_ordinals, other.keyword_ordinals,
                "{}",
                source.name
            );
            let rendered = crate::RulesTextRenderer::new(&node, crate::ReminderPolicy::None)
                .render_current(face.name, &face.abilities, &face.keywords, &[])
                .plain_text(&node)
                .unwrap();
            let expected = source.card_faces[index].oracle_text.as_deref().unwrap();
            let normalize = |text: &str| {
                crate::normalize_oracle_for_comparison(text, &source.keywords).unwrap()
            };
            assert_eq!(normalize(&rendered), normalize(expected), "{}", source.name);
        }
    }
}

#[test]
fn a_refused_back_face_refuses_the_whole_card() {
    let mut source = traveler();
    source.card_faces[1].oracle_text = Some(format!("{UNSUPPORTED}\nNightbound"));
    refused_for_the_unsupported_sentence(&source);
}

#[test]
fn meld_faces_lower_and_keep_the_catalog_relationship() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let sources = include_str!("../../../../fixtures/cards/foundation-meld-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<CardSource>(line).unwrap())
        .filter(|source| {
            matches!(
                source.name.as_str(),
                "Hanweir Battlements" | "Hanweir Garrison" | "Hanweir, the Writhing Township"
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(sources.len(), 3);
    let mut cards = Vec::new();
    for source in &sources {
        let (path, result) = compiler.compile_with_path(source, &rules);
        if source.name != "Hanweir Battlements" {
            assert_eq!(path, CompilePath::Node, "{}", source.name);
        }
        let card = result.unwrap();
        if source.name == "Hanweir Garrison" || source.name == "Hanweir, the Writhing Township" {
            assert!(card.abilities.iter().any(|ability| {
                ability
                    .program
                    .required_capabilities
                    .contains(&vizier_rules::Capability::CreateTokenProposal)
            }));
        }
        cards.push(card);
    }
    let linked = crate::ruleset_for_cards(&rules, &cards).unwrap();
    let catalog = crate::build_catalog(cards, &linked).unwrap();
    let garrison = catalog.id_for_name("Hanweir Garrison").unwrap();
    let pair = catalog.meld_pair(garrison).unwrap();
    assert_eq!(
        pair.result,
        catalog
            .id_for_name("Hanweir, the Writhing Township")
            .unwrap()
    );
    assert_eq!(catalog.card(garrison).unwrap().layout, crate::Layout::Meld);
}

#[test]
fn meld_part_and_result_programs_use_node_lowering() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    let fixture = include_str!("../../../../fixtures/cards/foundation-meld-exemplars.jsonl");
    let bro = include_str!("../../../../fixtures/cards/sets/BRO/candidates.jsonl");
    for (set, id) in [
        (fixture, "bce7e45d-b2c5-43aa-91a6-3a3c24f30850"),
        (fixture, "1c29ae09-cc93-4a2a-b432-3c78ae01c1ed"),
        (fixture, "6923cf6b-7d3e-4d95-abaf-1df1a04ac7c1"),
        (bro, "c396db03-bf11-4e20-b630-4f9aa8fd78da"),
    ] {
        let source = printed(set, id);
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{}", source.name);
        let card = result.unwrap();
        assert!(!card.abilities.is_empty(), "{}", source.name);
        assert!(card.abilities.iter().all(|ability| ability.face_index == 0));
        if source.name == "Bruna, the Fading Light" || source.name == "Midnight Scavengers" {
            assert_eq!(card.abilities[0].spec.targets.len(), 1);
            assert_eq!(
                card.abilities[0].spec.trigger.as_ref().unwrap().event,
                if source.name == "Bruna, the Fading Light" {
                    crate::TriggerEventKind::SpellCast
                } else {
                    crate::TriggerEventKind::ZoneChange
                }
            );
        }
    }
}

#[test]
fn meld_face_with_unsupported_ability_is_refused() {
    let fixture = include_str!("../../../../fixtures/cards/foundation-meld-exemplars.jsonl");
    let mut source = printed(fixture, "7cb29569-48e1-4782-9906-fad155ebfafe");
    source.oracle_text = Some(UNSUPPORTED.to_owned());
    refused_for_the_unsupported_sentence(&source);
}

#[test]
fn grouped_keywords_and_plain_reminders_preserve_instances_and_text() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = OracleGrammarCompiler::shared().unwrap();
    for (source, count) in [
        (
            printed(
                include_str!("../../../../fixtures/cards/sets/MSH/candidates.jsonl"),
                "ec9b74d0-e4fe-4764-b628-992a62f2a1cf",
            ),
            2,
        ),
        (
            printed(
                include_str!("../../../../fixtures/cards/sets/CMR/candidates.jsonl"),
                "b4d6747c-3516-4e71-be30-af007c6b1dc4",
            ),
            4,
        ),
        (
            printed(
                include_str!("../../../../fixtures/cards/sets/OGW/candidates.jsonl"),
                "4ffa7cc8-4774-430d-b898-5bd26366e124",
            ),
            1,
        ),
    ] {
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{}", source.name);
        let node = result.unwrap();
        let matched = compiler.compile(&source, &rules).unwrap();
        assert_eq!(node.abilities.len(), count);
        assert_eq!(matched.abilities.len(), count);
        for (ability, other) in node.abilities.iter().zip(&matched.abilities) {
            assert_eq!(ability.ordinal, 0);
            if count > 1 {
                assert_eq!(ability.program, other.program);
                assert_eq!(ability.spec.trigger, other.spec.trigger);
            }
        }
        let catalog = crate::compile_catalog(
            &rules,
            vec![node],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap()
        .catalog;
        let text = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .unwrap();
        let expected =
            crate::compiler_reminder::strip(source.oracle_text.as_ref().unwrap()).unwrap();
        assert_eq!(
            text,
            expected
                .lines()
                .map(str::trim_end)
                .collect::<Vec<_>>()
                .join("\n"),
            "{}",
            source.name
        );
    }
}
