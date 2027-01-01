//! Face-only registrations retain typed destinations and source order.
use crate::{CompiledCard, FrameSyntaxSubject, compile_oracle_fixture, default_ruleset};
const FIXTURE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/registered-frame-costs.jsonl"
));
fn compile(source: &str) -> CompiledCard {
    compile_oracle_fixture(source, &default_ruleset().unwrap())
        .unwrap_or_else(|error| panic!("{source}: {error:?}"))
}

#[test]
fn frame_fixture_exercises_each_registered_cost_and_typed_destination() {
    use std::collections::BTreeSet;
    crate::compiler_harmonize::tests::near_misses_do_not_erase_costs();
    crate::compiler_harmonize::tests::printed_costs_compile_render_and_roundtrip();
    let cards: Vec<_> = FIXTURE.lines().map(compile).collect();
    let mut observed = BTreeSet::new();
    for card in &cards {
        for registered in &card.frame_syntax {
            observed.insert(registered.identity().id);
            assert_eq!(
                registered.identity().fixtures,
                ["fixtures/cards/registered-frame-costs.jsonl"]
            );
            let source = registered.value();
            let face = &card.card.faces[source.face_index];
            assert!(!source.clause.is_empty());
            match source.subject {
                FrameSyntaxSubject::Keyword(ref keyword)
                | FrameSyntaxSubject::KeywordMetadata(ref keyword) => {
                    assert!(card.card.keywords.contains(keyword));
                }
                FrameSyntaxSubject::CastingRestriction(restriction) => {
                    assert!(card.card.casting_restrictions.contains(&restriction));
                }
                FrameSyntaxSubject::DeckRestriction(restriction) => {
                    assert!(card.card.deck_restrictions.contains(&restriction));
                }
                FrameSyntaxSubject::BestowCost => assert!(face.bestow_cost.is_some()),
                FrameSyntaxSubject::BuybackCost => assert!(face.buyback.is_some()),
                FrameSyntaxSubject::KickerCost => {
                    assert!(card.kicker_costs[source.face_index].is_some());
                }
                FrameSyntaxSubject::FreerunningCost => assert!(face.freerunning_cost.is_some()),
                FrameSyntaxSubject::ProwlCost => assert!(face.prowl_cost.is_some()),
                FrameSyntaxSubject::SpectacleCost => assert!(face.spectacle_cost.is_some()),
                FrameSyntaxSubject::Mayhem => assert!(face.mayhem.is_some()),
                FrameSyntaxSubject::FlashbackCost => assert!(face.flashback_cost.is_some()),
                FrameSyntaxSubject::HarmonizeCost => assert!(face.harmonize_cost.is_some()),
                FrameSyntaxSubject::EscapeCost => assert!(face.escape.is_some()),
                FrameSyntaxSubject::DisturbCost => assert!(face.disturb_cost.is_some()),
                FrameSyntaxSubject::ConvertedCastCost => {
                    assert!(face.converted_cast_cost.is_some());
                }
                FrameSyntaxSubject::SneakCost => assert!(face.sneak_cost.is_some()),
                FrameSyntaxSubject::SpliceCost(index) => assert!(face.splice.get(index).is_some()),
                FrameSyntaxSubject::Gift => assert!(face.gift.is_some()),
                FrameSyntaxSubject::EvokeCost => assert!(face.evoke_cost.is_some()),
                FrameSyntaxSubject::MadnessCost => assert!(face.madness_cost.is_some()),
                FrameSyntaxSubject::MiracleCost => assert!(face.miracle_cost.is_some()),
                FrameSyntaxSubject::SuspendCost => assert!(face.suspend.is_some()),
                FrameSyntaxSubject::MutateCost => {
                    assert!(!face.mutate.as_ref().unwrap().mana_cost.symbols.is_empty());
                }
                FrameSyntaxSubject::MutateGraveyardPermission => {
                    assert!(face.mutate.as_ref().unwrap().from_graveyard);
                }
                FrameSyntaxSubject::GraveyardDiscardPermission => {
                    assert!(face.graveyard_discard_permission.is_some());
                }
                FrameSyntaxSubject::PartnerWith(ref partner) => {
                    assert_eq!(card.card.partner_with.as_ref(), Some(partner));
                }
            }
        }
        let mut plain = card.clone();
        plain.frame_syntax.clear();
        assert_eq!(
            card.structured_evidence_hash(),
            plain.structured_evidence_hash()
        );
        crate::draft_evidence(std::slice::from_ref(card)).unwrap();
        assert!(crate::draft_evidence(&[plain]).is_err());
    }
    assert_eq!(
        observed,
        BTreeSet::from([
            "mtg.frame.bestow.mana",
            "mtg.frame.buyback",
            "mtg.frame.kicker.mana",
            "mtg.frame.flashback.mana",
            "mtg.frame.graveyard-power-cost.mana",
            "mtg.frame.escape.mana-exile",
            "mtg.frame.mutate.mana",
            "mtg.frame.mutate.graveyard",
            "mtg.frame.graveyard-discard.permission",
        ])
    );
    let evidence = crate::draft_evidence(&cards).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(FIXTURE, &evidence).unwrap();
    assert_eq!(
        crate::encode_cardpack(&crate::load_cardpack(&bytes).unwrap()).unwrap(),
        bytes
    );
    let bestow = &cards[0];
    assert!(
        !bestow.abilities.is_empty(),
        "Bestow still compiles its Aura spell body after recording its cost"
    );
    let mutate = &cards[5];
    assert_eq!(
        mutate.frame_syntax[0].value().subject,
        FrameSyntaxSubject::MutateGraveyardPermission
    );
    assert_eq!(
        mutate.frame_syntax[1].value().subject,
        FrameSyntaxSubject::MutateCost
    );
}

#[test]
fn frame_origins_keep_face_clause_positions_and_costs_do_not_create_effects() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-0000000000b0", "name": "Left // Right", "layout": "split",
        "type_line": "Sorcery // Sorcery", "card_faces": [
            {"name":"Left", "type_line":"Sorcery", "mana_cost":"{U}", "oracle_text":"Kicker {2}\nDraw a card."},
            {"name":"Right", "type_line":"Sorcery", "mana_cost":"{U}", "oracle_text":"Draw a card.\nFlashback {3}{U}"},
        ],
    }).to_string();
    let card = compile(&source);
    assert_eq!(
        card.frame_syntax
            .iter()
            .map(|item| (
                item.value().face_index,
                item.value().clause_index,
                item.value().source_start
            ))
            .collect::<Vec<_>>(),
        [(0, 0, 0), (1, 1, "Draw a card.\n".len())]
    );
    assert!(card.kicker_costs[0].is_some() && card.kicker_costs[1].is_none());
    assert!(
        card.card.faces[0].flashback_cost.is_none() && card.card.faces[1].flashback_cost.is_some()
    );
    assert_eq!(card.abilities.len(), 2);
    let changed = compile(&source.replace("Kicker {2}", "Kicker {3}"));
    assert_ne!(card.kicker_costs, changed.kicker_costs);
    assert_eq!(card.abilities, changed.abilities);
    assert_eq!(
        card.frame_syntax[0].identity(),
        changed.frame_syntax[0].identity()
    );
    assert_ne!(
        card.structured_evidence_hash(),
        changed.structured_evidence_hash()
    );
}

#[test]
fn duplicate_or_incomplete_frame_costs_refuse_the_complete_source() {
    for line in FIXTURE.lines() {
        let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
        let text = value["oracle_text"].as_str().unwrap();
        let first = text
            .lines()
            .find(|line| !line.starts_with("Draw "))
            .unwrap();
        value["oracle_text"] = format!("{text}\n{first}").into();
        compile_oracle_fixture(&value.to_string(), &default_ruleset().unwrap())
            .expect_err("duplicate printed cost");
    }
    let mut mutate: serde_json::Value =
        serde_json::from_str(FIXTURE.lines().last().unwrap()).unwrap();
    mutate["oracle_text"] =
        "You may cast this card from your graveyard using its mutate ability.".into();
    compile_oracle_fixture(&mutate.to_string(), &default_ruleset().unwrap())
        .expect_err("graveyard permission requires a Mutate cost");
}

#[test]
fn structured_frame_metadata_has_no_printed_source_record() {
    let mut source: crate::CardSource =
        serde_json::from_str(FIXTURE.lines().nth(3).unwrap()).unwrap();
    source.oracle_text = Some("Flashback {3}{U}".into());
    let card = crate::compile_structured_card(
        source,
        &[crate::StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: crate::compiler_draw::controller_draw_spell(1).0,
        }],
        &default_ruleset().unwrap(),
    )
    .unwrap();
    assert!(card.card.faces[0].flashback_cost.is_some());
    assert!(card.frame_syntax.is_empty());
}

#[cfg(feature = "oracle-grammar")]
#[test]
fn structured_transform_casting_declarations_require_the_front_face() {
    let disturb = include_str!("../../../fixtures/cards/registered-splice-sneak-disturb.jsonl");
    let convert = include_str!("../../../fixtures/cards/foundation-converted-cast.jsonl");
    let ruleset = default_ruleset().unwrap();
    for (line, is_disturb) in [
        (disturb.lines().next().unwrap(), true),
        (convert.lines().next().unwrap(), false),
    ] {
        let mut source: crate::CardSource = serde_json::from_str(line).unwrap();
        source.card_faces[1].oracle_text = Some(String::new());
        let card = crate::compile_structured_card(source.clone(), &[], &ruleset).unwrap();
        assert_eq!(card.card.faces[0].disturb_cost.is_some(), is_disturb);
        assert_eq!(
            card.card.faces[0].converted_cast_cost.is_some(),
            !is_disturb
        );
        assert!(card.frame_syntax.is_empty());

        let cost = source.card_faces[0].oracle_text.take().unwrap();
        source.card_faces[0].oracle_text = Some(String::new());
        source.card_faces[1].oracle_text = Some(cost);
        let failure = crate::compile_structured_card(source, &[], &ruleset)
            .expect_err("only the transform front may declare the cost");
        assert_eq!(failure.diagnostics[0].face, Some(1));
    }
}
