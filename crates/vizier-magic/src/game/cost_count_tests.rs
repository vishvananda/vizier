use crate::game::MagicEngine;
use crate::game::in_flight::InFlightSubject;
use crate::state::{Color, GameInt, ManaRequirement, StackChoices, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn discounts_count_only_casters_graveyard_and_only_reduce_the_subjects_generic_cost() {
    use crate::state::{CastMethod, RuleTag};
    for method in [CastMethod::Normal, CastMethod::Copy] {
        assert_eq!(crate::game::cast_method::face_marker(method), None);
    }
    assert_eq!(
        crate::game::cast_method::face_marker(CastMethod::Alternative(
            crate::game::madness::MADNESS_CAST
        )),
        Some(crate::game::madness::MADNESS_CAST)
    );
    assert_eq!(
        crate::game::cast_method::face_marker(CastMethod::Alternative(
            crate::game::escape::ESCAPE_CAST
        )),
        Some(crate::game::escape::ESCAPE_CAST)
    );
    assert_eq!(
        crate::game::cast_method::face_marker(CastMethod::Alternative(RuleTag(u32::MAX))),
        None
    );
    let source = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009701", "name":"Generic Graveyard Discount", "layout":"normal", "type_line":"Creature", "mana_cost":"{3}{G}", "oracle_text":"This spell costs {2} less to cast for each creature card in your graveyard.", "power":"2", "toughness":"2"}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009702", "name":"Generic Creature Card", "layout":"normal", "type_line":"Artifact Creature", "mana_cost":"{0}", "oracle_text":"", "power":"2", "toughness":"2"}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009703", "name":"Generic Artifact Card", "layout":"normal", "type_line":"Artifact", "mana_cost":"{3}{G}", "oracle_text":"{T}: Add {C}."}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    for (count, subject_zone) in [0, 1, 2, 4]
        .into_iter()
        .flat_map(|count| [ZoneKind::Hand, ZoneKind::Graveyard].map(|zone| (count, zone)))
    {
        let mut placements = vec![
            ("Generic Graveyard Discount", subject_zone, PlayerId(1)),
            ("Generic Artifact Card", ZoneKind::Hand, PlayerId(1)),
            (
                "Generic Graveyard Discount",
                ZoneKind::Battlefield,
                PlayerId(1),
            ),
            ("Generic Creature Card", ZoneKind::Graveyard, PlayerId(2)),
            ("Generic Creature Card", ZoneKind::Battlefield, PlayerId(1)),
            ("Generic Creature Card", ZoneKind::Hand, PlayerId(1)),
            ("Generic Artifact Card", ZoneKind::Graveyard, PlayerId(1)),
        ];
        placements.extend(std::iter::repeat_n(
            ("Generic Creature Card", ZoneKind::Graveyard, PlayerId(1)),
            count,
        ));
        let cards = placements
            .into_iter()
            .map(|(name, zone, owner)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([197; 16]),
            [197; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
        let source_object = engine
            .objects_in(engine.location(subject_zone, Some(PlayerId(1))))
            .iter()
            .copied()
            .find(|id| {
                engine.card_definition(*id) == pack.id_for_name("Generic Graveyard Discount")
            })
            .unwrap();
        let ordinary_object = hand
            .iter()
            .copied()
            .find(|id| engine.card_definition(*id) == pack.id_for_name("Generic Artifact Card"))
            .unwrap();
        for (object, discount) in [
            (source_object, (i64::try_from(count).unwrap() * 2).min(3)),
            (ordinary_object, 0),
        ] {
            let mut requirements = vec![
                ManaRequirement::Generic(GameInt::new(3)),
                ManaRequirement::Colored(Color::Green, GameInt::new(1)),
            ];
            let sources = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
            let applied = engine
                .apply_static_cost_modifiers_from_sources(
                    InFlightSubject::Cast(object),
                    &StackChoices::default(),
                    &mut requirements,
                    sources,
                    Some(PlayerId(1)),
                )
                .unwrap();
            let mut expected = Vec::new();
            if discount < 3 {
                expected.push(ManaRequirement::Generic(GameInt::new(3 - discount)));
            }
            expected.push(ManaRequirement::Colored(Color::Green, GameInt::new(1)));
            assert_eq!(requirements, expected);
            assert_eq!(
                applied
                    .reductions
                    .iter()
                    .map(|r| r.amount.get())
                    .sum::<i64>(),
                discount
            );
        }
    }
}
