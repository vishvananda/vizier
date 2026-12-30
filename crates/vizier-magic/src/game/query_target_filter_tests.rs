use super::*;
use crate::game::query::TargetObservation;
use crate::{
    CardPack, MagicEngine,
    state::{StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId, ZoneKind},
};
use vizier_core::MatchId;

#[test]
fn legal_target_queries_keep_order_and_repetition_and_refuse_missing_restrictions() {
    let cards = crate::game::test_support::supported_source()
        .lines()
        .filter(|line| {
            line.contains("\"name\":\"Mountain\"") || line.contains("\"name\":\"Lightning Bolt\"")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&cards).unwrap();
    let mountain = pack.id_for_name("Mountain").unwrap();
    let bolt = pack.id_for_name("Lightning Bolt").unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([43; 16]),
        [4; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, bolt]),
            (PlayerId(2), vec![mountain, mountain]),
        ],
        2,
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let source = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(bolt))
        .unwrap();
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .unwrap();
    let ability = engine.spell_ability(source).unwrap();
    let selected = vec![
        TargetRef::Player(PlayerId(2)),
        TargetRef::Object(land),
        TargetRef::Player(PlayerId(1)),
        TargetRef::Player(PlayerId(2)),
    ];
    let mut choices = StackChoices {
        target_groups: vec![TargetGroup {
            occurrence: TargetOccurrenceId(7),
            restriction: TargetSpecId(1),
            targets: selected,
        }],
        ..StackChoices::default()
    };
    for invalid in [false, true] {
        if invalid {
            choices.target_groups.push(TargetGroup {
                occurrence: TargetOccurrenceId(9),
                restriction: TargetSpecId(0),
                targets: vec![],
            });
        }
        let queries = AbilityTargetQueries {
            observation: TargetObservation::default(),
            query: engine.rules_query(),
            ability: ability.id,
            groups: &ability.targets,
            choices: &choices,
            source_controller: PlayerId(1),
            source: ObjectReference::Live(source),
            variables: None,
            settled: None,
        };
        let expected = vec![
            TargetRef::Player(PlayerId(2)),
            TargetRef::Player(PlayerId(1)),
            TargetRef::Player(PlayerId(2)),
        ];
        assert_eq!(
            queries.selected_legal_targets(ability.id),
            (!invalid).then_some(expected.clone())
        );
        assert_eq!(
            queries.selected_legal_targets_in_group(ability.id, 1),
            Some(expected)
        );
        assert_eq!(queries.selected_legal_targets_in_group(ability.id, 0), None);
    }
}

/// A query that the wrapper does not pass on reaches the default answer of
/// the trait, "not available", and stops a spell that the plain query serves.
#[test]
fn the_target_queries_pass_on_every_rules_query() {
    fn names(source: &str, header: &str) -> std::collections::BTreeSet<String> {
        source
            .split_once(header)
            .expect("the implementation is in its file")
            .1
            .lines()
            .take_while(|line| *line != "}")
            .filter_map(|line| line.strip_prefix("    fn ")?.split('(').next())
            .map(str::to_owned)
            .collect()
    }
    let rules = names(
        include_str!("query_context_runtime.rs"),
        "impl RuntimeQueries for RulesQuery<'_> {",
    );
    let targets = names(
        include_str!("query_ability_targets.rs"),
        "impl RuntimeQueries for AbilityTargetQueries<'_> {",
    );
    assert!(rules.len() > 100);
    assert_eq!(
        rules.difference(&targets).collect::<Vec<_>>(),
        Vec::<&String>::new()
    );
}

fn shared_controller_fixture() -> (MagicEngine, ObjectId, Vec<ObjectId>, ObjectId) {
    use crate::game::test_support::{BEARS, BOLT, CARDS};

    let cards = CARDS
        .lines()
        .filter(|line| line.contains(BEARS) || line.contains(BOLT))
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&cards).expect("fixture pack");
    let bear = pack.id_for_oracle(BEARS).expect("creature");
    let bolt = pack.id_for_oracle(BOLT).expect("source");
    let cards = [
        (bolt, PlayerId(1), ZoneKind::Hand),
        (bear, PlayerId(1), ZoneKind::Battlefield),
        (bear, PlayerId(2), ZoneKind::Battlefield),
        (bear, PlayerId(2), ZoneKind::Battlefield),
    ]
    .into_iter()
    .map(|(definition, owner, zone)| crate::PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let engine =
        MagicEngine::new_puzzle(MatchId([44; 16]), [44; 32], pack, &setup).expect("fixture game");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let mut ours = battlefield
        .iter()
        .copied()
        .filter(|id| engine.owner(*id) == Some(PlayerId(1)));
    let own = ours.next().expect("own creature");
    let theirs = battlefield
        .iter()
        .copied()
        .filter(|id| engine.owner(*id) == Some(PlayerId(2)))
        .collect();
    (engine, source, theirs, own)
}

fn shared_controller_definition(
    engine: &MagicEngine,
    opponent_only: bool,
) -> TargetGroupDefinition {
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let individual = if opponent_only {
        TargetPredicate::OpponentPermanentTypes(vec![creature])
    } else {
        TargetPredicate::PermanentTypes(vec![creature])
    };
    TargetGroupDefinition {
        maximum_source_counter: None,
        minimum: 2,
        maximum: 2,
        predicate: TargetPredicate::SameController(Box::new(individual)),
        distinct: true,
        chooser: vizier_content_magic::TargetChooser::AbilityController,
    }
}

fn check_shared_controller_group(
    engine: &MagicEngine,
    source: ObjectId,
    targets: &[ObjectId],
    opponent_only: bool,
    individual: &[bool],
    legal: &[ObjectId],
) {
    let ability = engine.spell_ability(source).expect("source ability");
    let groups = [shared_controller_definition(engine, opponent_only)];
    let choices = StackChoices {
        target_groups: vec![TargetGroup {
            occurrence: TargetOccurrenceId(1),
            restriction: TargetSpecId(1),
            targets: targets.iter().copied().map(TargetRef::Object).collect(),
        }],
        ..StackChoices::default()
    };
    let queries = AbilityTargetQueries {
        observation: TargetObservation::default(),
        query: engine.rules_query(),
        ability: ability.id,
        groups: &groups,
        choices: &choices,
        source_controller: PlayerId(1),
        source: ObjectReference::Live(source),
        variables: None,
        settled: None,
    };
    let actual_individual = choices.target_groups[0]
        .targets
        .iter()
        .map(|target| queries.individually_legal(1, target))
        .collect::<Vec<_>>();
    assert_eq!(actual_individual, individual);
    let expected = legal
        .iter()
        .copied()
        .map(TargetRef::Object)
        .collect::<Vec<_>>();
    assert_eq!(
        queries.selected_legal_targets_in_group(ability.id, 1),
        Some(expected.clone())
    );
    assert_eq!(queries.selected_legal_targets(ability.id), Some(expected));
    assert_eq!(queries.all_selected_targets_illegal(), legal.is_empty());
}

#[test]
fn shared_controller_resolution_keeps_the_surviving_legal_target() {
    let (mut engine, source, theirs, _) = shared_controller_fixture();
    assert_eq!(theirs.len(), 2);
    check_shared_controller_group(&engine, source, &theirs, true, &[true, true], &theirs);
    crate::game::test_support::move_to_zone(
        &mut engine,
        theirs[0],
        ZoneKind::Graveyard,
        Some(PlayerId(2)),
        crate::state::ObjectRole::ZoneCard,
        5000,
    );
    check_shared_controller_group(&engine, source, &theirs, true, &[false, true], &theirs[1..]);
}

#[test]
fn shared_controller_resolution_rejects_a_split_group() {
    let (engine, source, theirs, own) = shared_controller_fixture();
    let split = [theirs[0], own];
    // Isolate the group relation: both creatures satisfy the individual test.
    check_shared_controller_group(&engine, source, &split, false, &[true, true], &[]);
}
