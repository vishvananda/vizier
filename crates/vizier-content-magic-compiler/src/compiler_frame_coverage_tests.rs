use super::*;
use crate::{CompiledCard, default_ruleset};

const FIXTURES: [&str; 3] = [
    include_str!("../../../fixtures/cards/registered-frame-costs.jsonl"),
    include_str!("../../../fixtures/cards/registered-keyword-procedures.jsonl"),
    include_str!("../../../fixtures/cards/registered-card-restrictions.jsonl"),
];

fn failures(card: &CompiledCard) -> Vec<Diagnostic> {
    let mut coverage = card.coverage.clone();
    assert!(coverage.diagnostics.is_empty());
    validate_fields(
        &card.card,
        &card.kicker_costs,
        &card.frame_syntax,
        &mut coverage,
    );
    coverage.diagnostics
}

#[test]
fn dropping_each_parsed_frame_receipt_refuses_publication() {
    let rules = default_ruleset().unwrap();
    let mut checked = 0;
    for source in FIXTURES.into_iter().flat_map(str::lines) {
        let card = crate::compile_oracle_fixture(source, &rules).unwrap();
        assert!(failures(&card).is_empty());
        // Start from actual fixture receipts, independently of the gate's field
        // inventory, so forgetting to require a destination fails this test.
        for origin in &card.frame_syntax {
            let subject = &origin.value().subject;
            let face = match subject {
                FrameSyntaxSubject::Keyword(_) | FrameSyntaxSubject::KeywordMetadata(_) => continue,
                FrameSyntaxSubject::CastingRestriction(_)
                | FrameSyntaxSubject::DeckRestriction(_)
                | FrameSyntaxSubject::PartnerWith(_) => None,
                FrameSyntaxSubject::BestowCost
                | FrameSyntaxSubject::BuybackCost
                | FrameSyntaxSubject::KickerCost
                | FrameSyntaxSubject::FlashbackCost
                | FrameSyntaxSubject::HarmonizeCost
                | FrameSyntaxSubject::FreerunningCost
                | FrameSyntaxSubject::ProwlCost
                | FrameSyntaxSubject::SpectacleCost
                | FrameSyntaxSubject::Mayhem
                | FrameSyntaxSubject::DisturbCost
                | FrameSyntaxSubject::ConvertedCastCost
                | FrameSyntaxSubject::Gift
                | FrameSyntaxSubject::SneakCost
                | FrameSyntaxSubject::SpliceCost(_)
                | FrameSyntaxSubject::EscapeCost
                | FrameSyntaxSubject::EvokeCost
                | FrameSyntaxSubject::MadnessCost
                | FrameSyntaxSubject::MiracleCost
                | FrameSyntaxSubject::SuspendCost
                | FrameSyntaxSubject::MutateCost
                | FrameSyntaxSubject::MutateGraveyardPermission
                | FrameSyntaxSubject::GraveyardDiscardPermission => Some(origin.value().face_index),
            };
            let mut incomplete = card.clone();
            incomplete.frame_syntax.retain(|origin| {
                &origin.value().subject != subject
                    || face.is_some_and(|index| origin.value().face_index != index)
            });
            let errors = failures(&incomplete);
            assert_eq!(errors.len(), 1, "{}: {subject:?}", card.card.name);
            assert_eq!(errors[0].face, face);
            assert_eq!(errors[0].reason, crate::UnsupportedReason::InvalidSource);
            assert!(errors[0].detail.contains("has no accepting syntax record"));
            checked += 1;
        }
    }
    // Nine ordinary cost/permission destinations, four procedure fixtures
    // (including nonmana evoke), and three card restriction fixtures.
    assert_eq!(checked, 17);
}

#[test]
fn another_faces_cost_receipt_cannot_cover_a_missing_origin() {
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-0000000000b0",
        "name":"Left // Right", "layout":"split", "type_line":"Sorcery // Sorcery",
        "card_faces":[
            {"name":"Left", "type_line":"Sorcery", "mana_cost":"{U}",
             "oracle_text":"Kicker {2}\nDraw a card."},
            {"name":"Right", "type_line":"Sorcery", "mana_cost":"{U}",
             "oracle_text":"Kicker {3}\nDraw a card."}
        ]
    });
    let mut card =
        crate::compile_oracle_fixture(&source.to_string(), &default_ruleset().unwrap()).unwrap();
    card.frame_syntax
        .retain(|origin| origin.value().face_index == 1);
    let errors = failures(&card);
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].face, Some(0));
    assert!(errors[0].detail.contains("KickerCost"));
}
