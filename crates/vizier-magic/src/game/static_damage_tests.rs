use super::*;
use crate::game::prevention::DamageResolution;

const WARD: &str = "00000000-0000-4000-8000-000000000270";
const MARTYR: &str = "00000000-0000-4000-8000-000000000271";
const ANCHOR: &str = "00000000-0000-4000-8000-000000000272";
const ARTIFACT_SOURCE: &str = "00000000-0000-4000-8000-000000000273";
const CREATURE_SOURCE: &str = "00000000-0000-4000-8000-000000000274";

const STATIC_DAMAGE_CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000270","name":"Generic Artifact Ward","layout":"normal","mana_cost":"{0}","type_line":"Creature — Treefolk","oracle_text":"Prevent all damage that would be dealt to this creature by artifact sources.","power":"3","toughness":"5","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000271","name":"Generic Artifact Martyr","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"As long as this creature is untapped, all damage that would be dealt to you by artifacts is dealt to this creature instead.","power":"1","toughness":"6","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000272","name":"Generic Life Anchor","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"Damage that would reduce your life total to less than 1 reduces it to 1 instead.","power":"0","toughness":"1","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000273","name":"Artifact Damage Source","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","power":"2","toughness":"2","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000274","name":"Creature Damage Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","colors":["R"],"keywords":[]}"#,
);

fn engine(starting_life: i64, permanent: &str) -> (MagicEngine, ObjectId, ObjectId, ObjectId) {
    let pack = CardPack::from_json_lines(STATIC_DAMAGE_CARDS).expect("static damage card pack");
    let permanent_definition = pack.id_for_oracle(permanent).expect("permanent");
    let artifact = pack
        .id_for_oracle(ARTIFACT_SOURCE)
        .expect("artifact source");
    let creature = pack
        .id_for_oracle(CREATURE_SOURCE)
        .expect("creature source");
    let mut engine = MagicEngine::new_configured(
        MatchId(*b"static-damage-01"),
        [39; 32],
        pack,
        [
            (PlayerId(1), vec![permanent_definition, artifact, creature]),
            (PlayerId(2), vec![creature, creature, creature]),
        ],
        3,
        starting_life,
    )
    .expect("engine");
    let mut command = 1;
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, permanent);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::CastSpell { object: card },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, permanent);
    let artifact = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ARTIFACT_SOURCE);
    let creature = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CREATURE_SOURCE);
    (engine, permanent, artifact, creature)
}

fn object_damage(source: ObjectId, recipient: ObjectId, amount: i64) -> crate::state::DamageEvent {
    damage_event(
        source,
        crate::state::DamageRecipient::Object {
            object: recipient,
            amount: amount.into(),
        },
    )
}

fn player_damage(
    source: ObjectId,
    game: crate::state::GameInstanceId,
    player: PlayerId,
    amount: i64,
) -> crate::state::DamageEvent {
    damage_event(
        source,
        crate::state::DamageRecipient::Player {
            game,
            player,
            amount: amount.into(),
        },
    )
}

fn damage_event(
    source: ObjectId,
    recipient: crate::state::DamageRecipient,
) -> crate::state::DamageEvent {
    crate::state::DamageEvent {
        results: Vec::new(),
        assignments: vec![crate::state::DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![recipient],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    }
}

#[test]
fn static_prevention_filters_damage_source_characteristics() {
    let (engine, ward, artifact, creature) = engine(20, WARD);
    let DamageResolution::Complete { damage, .. } = engine
        .damage_after_prevention(object_damage(artifact, ward, 3))
        .expect("artifact damage prevention")
    else {
        panic!("one static prevention should not suspend");
    };
    let damage = damage.expect("the prevented damage records a receipt");
    assert!(damage.assignments.is_empty());
    let [crate::state::DamagePrevention::Receipt(receipt)] = damage.prevention.as_slice() else {
        panic!("one prevention receipt for the artifact source");
    };
    assert_eq!(receipt.source, ObjectReference::Live(artifact));
    assert_eq!(receipt.by, Some(ObjectReference::Live(ward)));
    assert_eq!(
        receipt.recipient,
        crate::state::DamageRecipient::Object {
            object: ward,
            amount: 3_i64.into(),
        },
    );

    let DamageResolution::Complete { damage, .. } = engine
        .damage_after_prevention(object_damage(creature, ward, 3))
        .expect("nonartifact damage")
    else {
        panic!("no applicable prevention should not suspend");
    };
    assert!(matches!(
        damage
            .and_then(|event| event.assignments.into_iter().next())
            .and_then(|assignment| assignment.recipients.into_iter().next()),
        Some(crate::state::DamageRecipient::Object { object, amount })
            if object == ward && amount.get() == 3
    ));
    assert_chosen_color_source_matches_only_the_designated_color();
}

fn designate_color(engine: &mut MagicEngine, object: ObjectId, color: crate::state::Color) {
    engine
        .state
        .objects_mut()
        .get_mut(object)
        .expect("designated object")
        .designations
        .push(crate::state::DesignationState {
            id: crate::state::DesignationOccurrenceId(900),
            kind: crate::state::CHOSEN_COLOR_DESIGNATION,
            slot: 0,
            value: crate::state::TypedValue::Color(color),
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(48)),
            created_at: crate::state::Timestamp(1),
            duration: crate::state::Duration::Permanent,
        });
}

fn chosen_color_matches(engine: &MagicEngine, source: ObjectId, restriction: ObjectId) -> bool {
    engine
        .rules_query()
        .static_damage_source_matches(
            &ObjectReference::Live(source),
            &vizier_content_magic::StaticDamageSource::ChosenColor,
            restriction,
        )
        .expect("chosen color source match")
}

/// Prismatic Ward's source filter reads the Aura's own chosen-colour
/// designation, so it must match that colour and nothing else.
fn assert_chosen_color_source_matches_only_the_designated_color() {
    let (mut engine, ward, artifact, creature) = engine(20, WARD);
    assert!(
        !chosen_color_matches(&engine, creature, ward),
        "no chosen color yet means no source matches"
    );
    designate_color(&mut engine, ward, crate::state::Color::Red);
    assert!(
        chosen_color_matches(&engine, creature, ward),
        "the red source matches the chosen red"
    );
    assert!(
        !chosen_color_matches(&engine, artifact, ward),
        "a colorless source never matches a chosen color"
    );

    assert_chosen_color_source_rejects_an_unchosen_color();
}

fn assert_chosen_color_source_rejects_an_unchosen_color() {
    let (mut engine, ward, _, creature) = engine(20, WARD);
    designate_color(&mut engine, ward, crate::state::Color::Blue);
    assert!(
        !chosen_color_matches(&engine, creature, ward),
        "the red source does not match a chosen blue"
    );
}

#[test]
fn untapped_static_redirection_moves_matching_player_damage_to_source() {
    let (mut engine, martyr, artifact, _) = engine(20, MARTYR);
    let game = engine.state.root_game;
    let DamageResolution::Complete { damage, .. } = engine
        .damage_after_prevention(player_damage(artifact, game, PlayerId(1), 4))
        .expect("artifact damage redirection")
    else {
        panic!("one static redirection should not suspend");
    };
    assert!(matches!(
        damage
            .and_then(|event| event.assignments.into_iter().next())
            .and_then(|assignment| assignment.recipients.into_iter().next()),
        Some(crate::state::DamageRecipient::Object { object, amount })
            if object == martyr && amount.get() == 4
    ));

    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(martyr)
        .expect("martyr")
        .role
    else {
        panic!("martyr permanent");
    };
    permanent.tapped = true;
    let DamageResolution::Complete { damage, .. } = engine
        .damage_after_prevention(player_damage(artifact, game, PlayerId(1), 4))
        .expect("tapped martyr")
    else {
        panic!("tapped static restriction should not suspend");
    };
    assert!(matches!(
        damage
            .and_then(|event| event.assignments.into_iter().next())
            .and_then(|assignment| assignment.recipients.into_iter().next()),
        Some(crate::state::DamageRecipient::Player { player, amount, .. })
            if player == PlayerId(1) && amount.get() == 4
    ));
}

#[test]
fn static_life_floor_caps_simultaneous_damage_at_one_life() {
    let (mut engine, _, artifact, creature) = engine(3, ANCHOR);
    let game = engine.state.root_game;
    let damage = crate::state::DamageEvent {
        results: Vec::new(),
        assignments: [artifact, creature]
            .into_iter()
            .map(|source| crate::state::DamageSourceAssignment {
                source: ObjectReference::Live(source),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![crate::state::DamageRecipient::Player {
                    game,
                    player: PlayerId(1),
                    amount: 2_i64.into(),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            })
            .collect(),
        prevention: Vec::new(),
    };
    let DamageResolution::Complete { damage, mutations } = engine
        .damage_after_prevention(damage)
        .expect("life-floor replacement")
    else {
        panic!("one static replacement should not suspend");
    };
    assert!(mutations.is_empty());
    let before = engine.state.clone();
    let before_batches = engine.batches().len();
    let mut driver = crate::game::test_support::Driver::new();
    driver.next_command = 10;
    committed(&engine.commit(
        driver.meta(&engine, PlayerId(1)),
        crate::state::RulesSource::Rule(crate::state::RuleTag(120)),
        vec![crate::state::MagicEventKind::DamageDealt(
            damage.expect("damage remained after prevention"),
        )],
    ));
    let batches = &engine.batches()[before_batches..];
    let damage = batches
        .iter()
        .flat_map(|batch| &batch.events)
        .find_map(|event| match &event.kind {
            crate::state::MagicEventKind::DamageDealt(damage) => Some(damage),
            _ => None,
        })
        .expect("committed damage event");
    assert_eq!(damage.assignments.len(), 2);
    for source in &damage.assignments {
        assert!(matches!(
            &source.recipients[..],
            [crate::state::DamageRecipient::Player { amount, .. }] if amount.get() == 2
        ));
    }
    assert!(damage.prevention.is_empty());
    assert_eq!(
        damage.results,
        [crate::state::DamageLifeLoss {
            game,
            player: PlayerId(1),
            amount: 2_i64.into()
        }]
    );
    assert_eq!(
        engine.rules_query().player(PlayerId(1)).unwrap().life.get(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(before, batches).unwrap(),
        engine.state
    );
}
