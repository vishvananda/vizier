use super::*;
use crate::game::in_flight::InFlightSubject;
use crate::state::{ObjectReference, StackChoices};
use crate::{AbilityActivation, CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005add","name":"Generic Saddle Subject","layout":"normal","type_line":"Creature — Mount","power":"5","toughness":"5","oracle_text":"Saddle 3","keywords":["Saddle"]}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000005ade","name":"Generic Saddle Helper","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":""}"#)).unwrap();
    let card = |name, owner, tapped| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone: ZoneKind::Battlefield,
        tapped,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card("Generic Saddle Subject", PlayerId(1), false),
        card("Generic Saddle Helper", PlayerId(1), false),
        card("Generic Saddle Helper", PlayerId(1), false),
        card("Generic Saddle Helper", PlayerId(1), true),
        card("Generic Saddle Helper", PlayerId(2), false),
        card("Generic Saddle Subject", PlayerId(1), false),
    ];
    MagicEngine::new_puzzle(
        MatchId([16; 16]),
        [16; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
pub(crate) fn shared_payment_excludes_self_duplicate_tapped_and_foreign_creatures() {
    let engine = engine();
    let objects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let [source, one, two, tapped, foreign, other] = objects else {
        panic!("fixture");
    };
    let subject = InFlightSubject::ActivatedAbility(AbilityActivation {
        source: *source,
        ability_ordinal: 0,
    });
    let choices = |objects: &[ObjectId]| StackChoices {
        ordered_objects: objects.iter().copied().map(ObjectReference::Live).collect(),
        ..StackChoices::default()
    };
    for selected in [
        vec![*source],
        vec![*one],
        vec![*one, *one],
        vec![*one, *tapped],
        vec![*one, *foreign],
    ] {
        assert!(
            !engine.additional_costs_satisfied(PlayerId(1), subject, &choices(&selected)),
            "{selected:?}"
        );
    }
    assert!(engine.additional_costs_satisfied(PlayerId(1), subject, &choices(&[*one, *two])));
    // No {T} symbol occurs in this cost: new helpers are allowed to pay it.
    let mut changes = Vec::new();
    plan(
        engine.rules_query(),
        &TargetRef::Object(*source),
        &mut changes,
    )
    .unwrap();
    plan(
        engine.rules_query(),
        &TargetRef::Object(*source),
        &mut changes,
    )
    .unwrap();
    assert_eq!(changes.len(), 1, "repeated resolution is idempotent");
    plan(
        engine.rules_query(),
        &TargetRef::Object(*other),
        &mut changes,
    )
    .unwrap();
    assert_eq!(
        changes.len(),
        2,
        "independent mounts retain independent designations"
    );
    assert!(
        matches!(&changes[1], MagicEventKind::ObjectDesignationsChanged { object, after, .. }
        if object == other && after.len() == 1 && after[0].kind == SADDLED_DESIGNATION)
    );
    assert!(
        matches!(&changes[0], MagicEventKind::ObjectDesignationsChanged { after, .. }
        if after.len() == 1 && after[0].kind == SADDLED_DESIGNATION
            && matches!(after[0].duration, Duration::UntilEndOfTurn(_)))
    );
}
