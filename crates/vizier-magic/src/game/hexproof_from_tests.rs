use super::query::TargetingContext;
use super::test_support::{CARDS, setup_battlefield};
use crate::state::ObjectReference;
use vizier_content_magic::{AbilityKind, ColorSet, HexproofFromQuality};
use vizier_core::{MatchId, PlayerId};

pub(super) fn qualified_hexproof_filters_source_colors_and_ability_controller() {
    let mut cards = CARDS.to_owned();
    let ids = [
        "00000000-0000-4000-8000-00000000ef00",
        "00000000-0000-4000-8000-00000000ef01",
        "00000000-0000-4000-8000-00000000ef02",
        "00000000-0000-4000-8000-00000000ef03",
        "00000000-0000-4000-8000-00000000ef04",
        "00000000-0000-4000-8000-00000000ef05",
    ];
    for (index, quality) in HexproofFromQuality::ALL.into_iter().enumerate() {
        let id = ids[index];
        cards.push('\n');
        cards.push_str(
            &serde_json::json!({
                "oracle_id": id, "name": format!("Generic Qualified Subject {index}"),
                "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Scout",
                "power": "2", "toughness": "3", "oracle_text": quality.oracle_name(),
                "keywords": ["Hexproof from", "Hexproof"],
            })
            .to_string(),
        );
    }
    let (engine, _, _, subjects, opponents) =
        setup_battlefield(MatchId(*b"hexproof-from!!!"), &cards, &ids, &[ids[0]]);
    let query = engine.rules_query();
    for (subject, quality) in subjects.into_iter().zip(HexproofFromQuality::ALL) {
        for bits in 0..32 {
            let colors = ColorSet::from_bits(bits).unwrap();
            for kind in [
                AbilityKind::Spell,
                AbilityKind::Activated,
                AbilityKind::Triggered,
            ] {
                let context = TargetingContext {
                    source_colors: Some(colors),
                    source_controller: Some(PlayerId(2)),
                    ability_kind: Some(kind),
                    ..TargetingContext::default()
                };
                // The source permanent belongs to the subject's controller;
                // control of the spell/ability, not its source, is decisive.
                assert_eq!(
                    query.allows_targeting(subject, &ObjectReference::Live(subject), context),
                    !quality.matches(colors)
                );
                assert!(query.allows_targeting(
                    subject,
                    &ObjectReference::Live(opponents[0]),
                    TargetingContext {
                        source_controller: Some(PlayerId(1)),
                        ..context
                    }
                ));
            }
        }
        // Colorless source, with no supplied colors/controller override.
        assert!(query.allows_targeting(
            subject,
            &ObjectReference::Live(opponents[0]),
            TargetingContext::default()
        ));
    }
}
