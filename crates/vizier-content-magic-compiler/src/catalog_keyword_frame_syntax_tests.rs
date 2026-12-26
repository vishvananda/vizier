//! A printed keyword can bind both a procedure and its separate face fields.
use super::*;
use crate::{CatalogRulesTextPolicy, compile_catalog, compile_oracle_fixture, default_ruleset};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-keyword-procedures.jsonl"
));
fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().unwrap()).unwrap()
}
fn catalog(card: CompiledCard) -> crate::CompiledCatalog {
    compile_catalog(
        &default_ruleset().unwrap(),
        vec![card],
        None,
        CatalogRulesTextPolicy::RequireComplete,
    )
    .unwrap()
}
#[test]
fn keyword_costs_bind_to_the_printed_procedure() {
    let expected = [
        ("mtg.keyword.evoke.mana", FrameSyntaxSubject::EvokeCost),
        ("mtg.keyword.evoke.exile", FrameSyntaxSubject::EvokeCost),
        ("mtg.keyword.madness.mana", FrameSyntaxSubject::MadnessCost),
        ("mtg.keyword.suspend.mana", FrameSyntaxSubject::SuspendCost),
    ];
    for (line, (id, subject)) in FIXTURE.lines().take(4).zip(expected) {
        let card = compile(line);
        assert_eq!(card.frame_syntax.len(), 1);
        let frame = &card.frame_syntax[0];
        assert_eq!(frame.identity().id, id);
        assert_eq!(
            frame.identity().fixtures,
            ["fixtures/cards/registered-keyword-procedures.jsonl"]
        );
        assert_eq!(frame.value().subject, subject);
        assert_eq!(card.abilities[0].source, frame.value().clause);
        let mut without_origin = card.clone();
        without_origin.frame_syntax.clear();
        assert_eq!(
            card.structured_evidence_hash(),
            without_origin.structured_evidence_hash()
        );
        crate::draft_evidence(std::slice::from_ref(&card)).unwrap();
        assert!(crate::draft_evidence(&[without_origin]).is_err());
        let result = catalog(card);
        assert_eq!(result.frame_syntax.records.len(), 1);
        assert_eq!(result.frame_syntax.records[0].syntax.id, id);
        let definition = &result.frame_syntax.records[0].definition;
        match id {
            "mtg.keyword.evoke.exile" => assert!(
                matches!(definition, FrameDefinition::Evoke { additional, .. } if additional == &[AdditionalCostDefinition::ExileCardFromHand { color: Some(crate::ManaColor::Green), mana_value_x: false, count: 1 }])
            ),
            "mtg.keyword.suspend.mana" => assert!(matches!(
                definition,
                FrameDefinition::Suspend {
                    time_counters: 3,
                    ..
                }
            )),
            "mtg.keyword.evoke.mana" => assert!(
                matches!(definition, FrameDefinition::Evoke { additional, .. } if additional.is_empty())
            ),
            "mtg.keyword.madness.mana" => assert!(matches!(definition, FrameDefinition::Mana(_))),
            _ => unreachable!(),
        }
    }
    for line in FIXTURE.lines().skip(4) {
        assert!(
            compile(line).frame_syntax.is_empty(),
            "Warp and Station bind through their AST abilities"
        );
    }
}
#[test]
fn changed_keyword_fields_refuse_old_bindings_even_with_identical_triggers() {
    let lines = FIXTURE.lines().collect::<Vec<_>>();
    for (index, from, to) in [
        (0, "{1}{G}", "{4}{G}"),
        (1, "a green card", "a red card"),
        (2, "{2}{B}", "{4}{B}"),
        (3, "Suspend 3", "Suspend 5"),
        (3, "{U}", "{B}"),
    ] {
        let original = compile(lines[index]);
        let changed = compile(&lines[index].replace(from, to));
        assert_eq!(original.abilities[0].spec, changed.abilities[0].spec);
        assert_eq!(original.abilities[0].program, changed.abilities[0].program);
        assert_eq!(
            original.frame_syntax[0].identity(),
            changed.frame_syntax[0].identity()
        );
        let pending = prepare(std::slice::from_ref(&original)).unwrap();
        let result = catalog(changed);
        assert!(bind(pending, &result.catalog).is_err());
        let original_catalog = catalog(original);
        assert_ne!(
            original_catalog.frame_syntax.records[0].definition,
            result.frame_syntax.records[0].definition
        );
        assert_ne!(
            original_catalog.frame_syntax.catalog_hash,
            result.frame_syntax.catalog_hash
        );
    }
}
#[test]
fn mixed_keyword_dispatch_preserves_positions_and_warp_permission() {
    let mut source: serde_json::Value =
        serde_json::from_str(FIXTURE.lines().next().unwrap()).unwrap();
    let text = "You may cast this card from your graveyard using its warp ability.\nSuspend 3—{U}\nWarp {1}\nEvoke {G}\nMadness {B}";
    source["oracle_text"] = text.into();
    source["keywords"] = serde_json::json!(["Warp", "Suspend", "Evoke", "Madness"]);
    let card = compile(&source.to_string());
    assert_eq!(
        card.frame_syntax
            .iter()
            .map(|frame| (frame.value().clause_index, frame.value().subject.clone()))
            .collect::<Vec<_>>(),
        [
            (1, FrameSyntaxSubject::SuspendCost),
            (3, FrameSyntaxSubject::EvokeCost),
            (4, FrameSyntaxSubject::MadnessCost),
        ]
    );
    for frame in &card.frame_syntax {
        assert_eq!(frame.value().face_index, 0);
        assert_eq!(
            &text[frame.value().source_start..][..frame.value().clause.len()],
            frame.value().clause
        );
    }
    let warp = card
        .abilities
        .iter()
        .find(|ability| ability.mechanic_id == "warp")
        .unwrap();
    assert!(
        warp.spec
            .active_zones
            .contains(&crate::AbilityZone::Graveyard)
    );
    assert_eq!(catalog(card).frame_syntax.records.len(), 3);
}
#[test]
fn structured_keyword_metadata_does_not_claim_printed_frame_origins() {
    for line in FIXTURE.lines().take(4) {
        let parsed = compile(line);
        let abilities = if parsed.card.faces[0].suspend.is_some() {
            vec![crate::StructuredAbility {
                face_index: 0,
                ordinal: 0,
                ast: parsed.abilities[0].ast.clone(),
            }]
        } else {
            Vec::new()
        };
        let structured = crate::compile_structured_card(
            serde_json::from_str(line).unwrap(),
            &abilities,
            &default_ruleset().unwrap(),
        )
        .unwrap();
        assert!(structured.frame_syntax.is_empty());
        assert!(
            structured
                .abilities
                .iter()
                .all(|ability| ability.syntax_origin.is_none())
        );
        assert_eq!(
            structured.card.faces[0].evoke_cost,
            parsed.card.faces[0].evoke_cost
        );
        assert_eq!(
            structured.card.faces[0].evoke_exile_color,
            parsed.card.faces[0].evoke_exile_color
        );
        assert_eq!(
            structured.card.faces[0].madness_cost,
            parsed.card.faces[0].madness_cost
        );
        assert_eq!(
            structured.card.faces[0].suspend,
            parsed.card.faces[0].suspend
        );
    }
}
