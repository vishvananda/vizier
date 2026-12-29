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

/// The announced target, rather than the caster, supplies the controller
/// whose current graveyard qualifies the reduction.
#[test]
fn printed_target_reduction_reads_the_selected_controllers_graveyard() {
    use crate::game::evaluator::RuntimeQueries as _;
    use crate::game::test_support::node_fixture_pack;

    let source = [
        serde_json::json!({"oracle_id":"fdac480b-03b5-4ece-b42a-e6928b609419", "name":"Lullmage's Domination", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{X}{U}{U}{U}", "oracle_text":"This spell costs {3} less to cast if it targets a creature whose controller has eight or more cards in their graveyard.\nGain control of target creature with mana value X."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b263", "name":"Graveyard Count Test Creature", "layout":"normal", "type_line":"Creature", "mana_cost":"{4}", "oracle_text":"", "power":"2", "toughness":"2"}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    for opposing_graveyard in [7, 8] {
        let pack = node_fixture_pack(&source);
        let card = |name: &str, owner, zone| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            card("Lullmage's Domination", PlayerId(1), ZoneKind::Hand),
            card(
                "Graveyard Count Test Creature",
                PlayerId(1),
                ZoneKind::Battlefield,
            ),
            card(
                "Graveyard Count Test Creature",
                PlayerId(2),
                ZoneKind::Battlefield,
            ),
        ];
        cards.extend((0..8).map(|_| {
            card(
                "Graveyard Count Test Creature",
                PlayerId(1),
                ZoneKind::Graveyard,
            )
        }));
        cards.extend((0..opposing_graveyard).map(|_| {
            card(
                "Graveyard Count Test Creature",
                PlayerId(2),
                ZoneKind::Graveyard,
            )
        }));
        let engine = MagicEngine::new_puzzle(
            MatchId([186; 16]),
            [186; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let query = engine.rules_query();
        assert_eq!(query.player_graveyard_card_count(PlayerId(1)), Some(8));
        assert_eq!(
            query.player_graveyard_card_count(PlayerId(2)),
            Some(i64::from(opposing_graveyard))
        );
        assert_eq!(query.player_graveyard_card_count(PlayerId(3)), None);
        let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
        let board = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        let target = |controller| {
            *board
                .iter()
                .find(|object| engine.controller(**object) == Some(controller))
                .unwrap()
        };
        // Target legality must be probed at the chosen X: both creatures have
        // mana value four, and only their own controllers' counts qualify.
        let subject = InFlightSubject::Cast(spell);
        let mut x_four = StackChoices::default();
        x_four
            .variables
            .insert(crate::state::VariableId(0), vizier_core::CheckedI64::new(4));
        let groups = engine.legal_target_groups_for_subject_with_choices(subject, &x_four);
        let mut opposing_only = groups.clone();
        opposing_only[0]
            .legal_targets
            .retain(|candidate| *candidate == crate::game::Target::Object(target(PlayerId(2))));
        assert_eq!(
            crate::game::cost_condition::can_offer(
                &engine,
                subject,
                Some(PlayerId(1)),
                &opposing_only
            ),
            opposing_graveyard == 8
        );
        assert!(engine.cost_reducing_targets(subject, &x_four).is_some());
        let mut x_three = x_four.clone();
        x_three
            .variables
            .insert(crate::state::VariableId(0), vizier_core::CheckedI64::new(3));
        assert!(engine.cost_reducing_targets(subject, &x_three).is_none());
        for (targets, expected) in [
            (vec![TargetRef::Object(target(PlayerId(1)))], 3),
            (
                vec![TargetRef::Object(target(PlayerId(2)))],
                if opposing_graveyard == 8 { 3 } else { 0 },
            ),
            (vec![], 0),
        ] {
            let mut requirements = vec![
                ManaRequirement::Generic(GameInt::new(4)),
                ManaRequirement::Colored(Color::Blue, GameInt::new(3)),
            ];
            let applied = engine
                .apply_static_cost_modifiers_from_sources(
                    InFlightSubject::Cast(spell),
                    &choices(targets),
                    &mut requirements,
                    &[],
                    Some(PlayerId(1)),
                )
                .unwrap();
            assert_eq!(
                requirements[0],
                ManaRequirement::Generic(GameInt::new(4 - expected))
            );
            assert_eq!(
                requirements[1],
                ManaRequirement::Colored(Color::Blue, GameInt::new(3))
            );
            assert_eq!(
                applied
                    .reductions
                    .iter()
                    .map(|r| r.amount.get())
                    .sum::<i64>(),
                expected
            );
        }
    }
}

#[test]
fn printed_target_cost_x_range_keeps_affordable_isolated_values() {
    use crate::game::test_support::node_fixture_pack;
    let source = [
        serde_json::json!({"oracle_id":"fdac480b-03b5-4ece-b42a-e6928b609419", "name":"Lullmage's Domination", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{X}{U}{U}{U}", "oracle_text":"This spell costs {3} less to cast if it targets a creature whose controller has eight or more cards in their graveyard.\nGain control of target creature with mana value X."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b274", "name":"Range Creature Four", "layout":"normal", "type_line":"Creature", "mana_cost":"{4}", "oracle_text":"", "power":"2", "toughness":"2"}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b275", "name":"Range Creature Five", "layout":"normal", "type_line":"Creature", "mana_cost":"{5}", "oracle_text":"", "power":"2", "toughness":"2"}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b276", "name":"Range Creature Six", "layout":"normal", "type_line":"Creature", "mana_cost":"{6}", "oracle_text":"", "power":"2", "toughness":"2"}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000b277", "name":"Island", "layout":"normal", "type_line":"Basic Land — Island", "oracle_text":"({T}: Add {U}.)"}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = node_fixture_pack(&source);
    let card = |name: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Lullmage's Domination", PlayerId(1), ZoneKind::Hand),
        card("Range Creature Four", PlayerId(1), ZoneKind::Battlefield),
        card("Range Creature Five", PlayerId(2), ZoneKind::Battlefield),
        card("Range Creature Six", PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..6).map(|_| card("Island", PlayerId(1), ZoneKind::Battlefield)));
    cards.extend((0..8).map(|_| card("Range Creature Four", PlayerId(1), ZoneKind::Graveyard)));
    cards.extend((0..7).map(|_| card("Range Creature Five", PlayerId(2), ZoneKind::Graveyard)));
    let engine = MagicEngine::new_puzzle(
        MatchId([188; 16]),
        [188; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let subject = InFlightSubject::Cast(spell);
    assert!(
        engine.exact_mana_value_target(subject),
        "printed target shape"
    );
    let range = engine
        .payable_variable_range(PlayerId(1), subject)
        .unwrap()
        .expect("payable values");
    assert_eq!(
        range
            .allowed_values
            .iter()
            .map(|x| x.get())
            .collect::<Vec<_>>(),
        vec![4, 6]
    );
    assert!(!range.allowed_values.iter().any(|x| x.get() == 5));
}
