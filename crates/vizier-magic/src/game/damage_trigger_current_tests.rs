use super::*;
use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
use crate::state::{CopyState, DamageSourceAssignment, Timestamp, derive_copiable_values};
use vizier_core::{MatchId, PlayerId};

pub(in crate::game) fn inherited_damage_triggers_keep_instances_and_current_source() {
    const OBSERVER: &str = "00000000-0000-4000-8000-000000001b01";
    super::mana_tests::damage_mana_keeps_amount_without_changing_other_combat_capture_shapes();
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001b01","name":"Generic Damage Observer","layout":"normal","type_line":"Creature — Beast","oracle_text":"Whenever this creature deals combat damage to a player, draw a card.","power":"2","toughness":"2"}"#
    );
    let (mut engine, _, _, sources, _) = setup_battlefield(
        MatchId(*b"damage-current01"),
        &cards,
        &[BEARS, BEARS, OBSERVER],
        &[],
    );
    let template_source = sources[2];
    let values = derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        template_source,
    )
    .unwrap();
    let ability = values.abilities[0];
    for (source, count) in [(sources[0], 2), (sources[1], 1)] {
        let mut copied = values.clone();
        copied.abilities = vec![ability; count].into();
        let crate::state::Representation::CardLike(card) = &mut engine
            .state
            .objects_mut()
            .get_mut(source)
            .unwrap()
            .representation
        else {
            panic!("card");
        };
        card.copy = Some(Box::new(CopyState {
            copiable: copied,
            copied_from: ObjectReference::Live(template_source),
            creator: None,
            established_at: Timestamp(0),
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        }));
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    for (source, expected) in [(sources[0], 2), (sources[1], 1)] {
        let current = engine.current_characteristics(source).unwrap();
        assert_eq!(
            engine
                .rules_query()
                .ability_instance_count(source, ability, &current.abilities,)
                .unwrap(),
            expected,
            "inherited trigger instances survive membership deduplication"
        );
    }
    let damage = |combat, amount| DamageEvent {
        results: Vec::new(),
        assignments: sources[..2]
            .iter()
            .map(|source| DamageSourceAssignment {
                source: ObjectReference::Live(*source),
                combat,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: engine.state.active_flow_address().game,
                    player: PlayerId(2),
                    amount,
                }],
                exceptions: crate::state::DamageExceptions::default(),
            })
            .collect(),
        prevention: Vec::new(),
    };
    let damage = [
        damage(false, 4.into()),
        damage(true, 0.into()),
        damage(true, 4.into()),
    ];
    let mut observed = Vec::new();
    for event in &damage[..2] {
        collect(
            (&engine).into(),
            event,
            &std::collections::BTreeMap::default(),
            EventSeq(10),
            &mut observed,
        )
        .unwrap();
    }
    assert!(observed.is_empty());
    collect(
        (&engine).into(),
        &damage[2],
        &std::collections::BTreeMap::default(),
        EventSeq(11),
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 3);
    assert_eq!(
        observed
            .iter()
            .filter(|trigger| trigger.source == ObjectReference::Live(sources[0]))
            .count(),
        2
    );
    assert!(
        observed
            .iter()
            .all(|trigger| trigger.controller == PlayerId(1)
                && trigger.ability.id == ability
                && trigger.captured == [TypedValue::Player(PlayerId(2))])
    );
    let restored = super::super::MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    let mut restored_observed = Vec::new();
    collect(
        (&restored).into(),
        &damage[2],
        &std::collections::BTreeMap::default(),
        EventSeq(11),
        &mut restored_observed,
    )
    .unwrap();
    assert_eq!(restored_observed.len(), observed.len());
    assert_eq!(
        restored_observed
            .iter()
            .map(|trigger| (&trigger.source, trigger.ability.id))
            .collect::<Vec<_>>(),
        observed
            .iter()
            .map(|trigger| (&trigger.source, trigger.ability.id))
            .collect::<Vec<_>>()
    );
    for source in &sources[..2] {
        let crate::state::Representation::CardLike(card) = &mut engine
            .state
            .objects_mut()
            .get_mut(*source)
            .unwrap()
            .representation
        else {
            panic!("card");
        };
        card.copy = None;
    }
    observed.clear();
    collect(
        (&engine).into(),
        &damage[2],
        &std::collections::BTreeMap::default(),
        EventSeq(12),
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "removed inherited abilities do not observe later damage"
    );
}
