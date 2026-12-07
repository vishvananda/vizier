use super::*;
use crate::game::test_support::move_to_zone;
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, MagicEngine};
use vizier_core::MatchId;

pub(crate) fn source_mana_value_uses_retained_information_and_exact_library_membership() {
    let source = [
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f531","name":"Generic Source","layout":"normal","mana_cost":"{3}","type_line":"Creature","power":"2","toughness":"2","oracle_text":""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f532","name":"Generic Equal Sorcery","layout":"normal","mana_cost":"{1}{U}{B}","type_line":"Sorcery","oracle_text":"Draw a card."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f533","name":"Generic Lower","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f534","name":"Generic Higher","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f535","name":"Generic Zero","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {U}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f536","name":"Generic X","layout":"normal","mana_cost":"{X}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
    ].join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let names = [
        "Generic Source",
        "Generic Equal Sorcery",
        "Generic Lower",
        "Generic Higher",
        "Generic Zero",
        "Generic X",
    ];
    let definitions = names.map(|name| pack.id_for_name(name).unwrap());
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([53; 16]),
        [53; 32],
        pack,
        [
            (PlayerId(1), definitions.to_vec()),
            (PlayerId(2), definitions.to_vec()),
        ],
        6,
    )
    .unwrap();
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let objects = definitions.map(|definition| {
        *hand
            .iter()
            .find(|object| engine.card_definition(**object) == Some(definition))
            .unwrap()
    });
    let predicate = TargetPredicate::SourceControllerLibraryCardWithSourceManaValue;
    assert!(!matches(
        engine.rules_query(),
        &predicate,
        PlayerId(1),
        &ObjectReference::Live(objects[0]),
        &TargetRef::Object(objects[1])
    ));
    for (index, object) in objects.iter().enumerate() {
        move_to_zone(
            &mut engine,
            *object,
            if index == 0 {
                ZoneKind::Graveyard
            } else {
                ZoneKind::Library
            },
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            index as u64 + 1,
        );
    }
    let retained = ObjectReference::LastKnown(
        engine
            .state
            .last_known
            .iter()
            .find(|(_, snapshot)| snapshot.object.id == objects[0])
            .unwrap()
            .0,
    );
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))));
    let current = definitions.map(|definition| {
        library
            .iter()
            .find(|object| engine.card_definition(**object) == Some(definition))
            .copied()
    });
    for (index, object) in current.iter().enumerate().skip(1) {
        assert_eq!(
            matches(
                engine.rules_query(),
                &predicate,
                PlayerId(1),
                &retained,
                &TargetRef::Object(object.unwrap())
            ),
            index == 1
        );
    }
    assert!(!matches(
        engine.rules_query(),
        &predicate,
        PlayerId(2),
        &retained,
        &TargetRef::Object(current[1].unwrap())
    ));
    assert!(!matches(
        engine.rules_query(),
        &predicate,
        PlayerId(1),
        &ObjectReference::Live(objects[0]),
        &TargetRef::Object(current[1].unwrap())
    ));
    assert!(matches(
        engine.rules_query(),
        &predicate,
        PlayerId(1),
        &ObjectReference::Live(current[4].unwrap()),
        &TargetRef::Object(current[5].unwrap())
    ));
}
