use super::*;
use crate::state::{
    Color, GameInt, ManaRequirement, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId,
    ZoneKind,
};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

fn fixture(amount: u32) -> (MagicEngine, Vec<ObjectId>) {
    let source = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009381", "name":"Generic Conditional Discount", "layout":"normal", "type_line":"Instant", "mana_cost":"{4}{W}", "oracle_text":format!("This spell costs {{{amount}}} less to cast if it targets a tapped creature.\nExile target creature.")}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009382", "name":"Generic Creature", "layout":"normal", "type_line":"Creature", "mana_cost":"{0}", "oracle_text":"", "power":"2", "toughness":"2"}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009383", "name":"Generic Artifact", "layout":"normal", "type_line":"Artifact", "mana_cost":"{0}", "oracle_text":"{T}: Add {C}."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000009384", "name":"Generic Ordinary Spell", "layout":"normal", "type_line":"Instant", "mana_cost":"{4}{W}", "oracle_text":"Exile target creature."}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let cards = [
        ("Generic Conditional Discount", ZoneKind::Hand, false),
        ("Generic Creature", ZoneKind::Battlefield, true),
        ("Generic Creature", ZoneKind::Battlefield, false),
        ("Generic Artifact", ZoneKind::Battlefield, true),
        ("Generic Ordinary Spell", ZoneKind::Hand, false),
    ]
    .into_iter()
    .map(|(name, zone, tapped)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([187; 16]),
        [187; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let board = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let objects = vec![hand[0], board[0], board[1], board[2], hand[1]];
    (engine, objects)
}

fn choices(targets: Vec<TargetRef>) -> StackChoices {
    StackChoices {
        target_groups: vec![TargetGroup {
            occurrence: TargetOccurrenceId(0),
            restriction: TargetSpecId(0),
            targets,
        }],
        ..StackChoices::default()
    }
}

pub(crate) fn reduction_uses_only_selected_tapped_creatures_and_only_its_own_spell() {
    let (engine, objects) = fixture(2);
    for (subject, targets, reduction) in [
        (objects[0], vec![TargetRef::Object(objects[1])], 2),
        (objects[0], vec![TargetRef::Object(objects[2])], 0),
        (objects[0], vec![TargetRef::Object(objects[3])], 0),
        (objects[0], vec![TargetRef::Player(PlayerId(2))], 0),
        (objects[0], vec![], 0),
        (
            objects[0],
            vec![TargetRef::Object(objects[1]), TargetRef::Object(objects[2])],
            2,
        ),
        (objects[4], vec![TargetRef::Object(objects[1])], 0),
    ] {
        let mut requirements = vec![
            ManaRequirement::Generic(GameInt::new(4)),
            ManaRequirement::Colored(Color::White, GameInt::new(1)),
        ];
        let applied = engine
            .apply_static_cost_modifiers_from_sources(
                InFlightSubject::Cast(subject),
                &choices(targets),
                &mut requirements,
                &[],
                Some(PlayerId(1)),
            )
            .unwrap();
        assert_eq!(
            requirements[0],
            ManaRequirement::Generic(GameInt::new(4 - reduction))
        );
        assert_eq!(
            requirements[1],
            ManaRequirement::Colored(Color::White, GameInt::new(1))
        );
        assert_eq!(
            applied
                .reductions
                .iter()
                .map(|r| r.amount.get())
                .sum::<i64>(),
            reduction
        );
    }
    assert!(!matches(
        &engine,
        InFlightSubject::Cast(objects[4]),
        objects[0],
        Some(PlayerId(1)),
        &choices(vec![TargetRef::Object(objects[1])])
    ));
}

pub(crate) fn excessive_reduction_preserves_colored_mana_and_records_only_generic_paid() {
    let (engine, objects) = fixture(9);
    let mut requirements = vec![
        ManaRequirement::Generic(GameInt::new(4)),
        ManaRequirement::Colored(Color::White, GameInt::new(1)),
    ];
    let applied = engine
        .apply_static_cost_modifiers_from_sources(
            InFlightSubject::Cast(objects[0]),
            &choices(vec![TargetRef::Object(objects[1])]),
            &mut requirements,
            &[],
            Some(PlayerId(1)),
        )
        .unwrap();
    assert_eq!(
        requirements,
        vec![ManaRequirement::Colored(Color::White, GameInt::new(1))]
    );
    assert_eq!(applied.reductions.len(), 1);
    assert_eq!(applied.reductions[0].amount, GameInt::new(4));
    assert_eq!(
        applied.reductions[0].source,
        crate::state::RulesSource::Object(ObjectReference::Live(objects[0]))
    );
}
