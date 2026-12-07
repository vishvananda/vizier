use super::push_mutation;
use crate::game::command::BoundaryPlan;
use crate::game::test_support::{BEARS, CARDS, setup_battlefield};
use crate::game::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    FaceOrientation, MagicEventKind, ObjectReference, ObjectRole, RuleTag, RulesSource, TargetRef,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const ADEPT: &str = "00000000-0000-4000-8000-00000000f701";

fn setup(oracle: &'static str) -> (MagicEngine, vizier_core::ObjectId) {
    let source = include_str!("../../../../fixtures/cards/foundation-flip.jsonl");
    let (engine, _, _, objects, _) = setup_battlefield(
        MatchId([71; 16]),
        &format!("{CARDS}\n{source}"),
        &[oracle],
        &[],
    );
    (engine, objects[0])
}

fn apply(engine: &mut MagicEngine, events: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.commit_plan(
            meta,
            RulesSource::Rule(RuleTag(710)),
            BoundaryPlan {
                before: events,
                ..BoundaryPlan::default()
            }
        ),
        MagicOutcome::Committed(_)
    ));
}

pub(crate) fn flip_is_one_way_and_preserves_incarnation_permanent_state_and_mana() {
    let (mut engine, object) = setup(ADEPT);
    let initial = engine.state.objects().get(object).unwrap().clone();
    let reference = ObjectReference::Live(object);
    let mana = engine
        .rules_query()
        .object_reference_mana_value(&reference)
        .unwrap();
    let mut events = Vec::new();
    push_mutation(
        engine.rules_query(),
        &TargetRef::Object(object),
        &mut events,
    )
    .unwrap();
    assert_eq!(events.len(), 1);
    apply(&mut engine, events);
    let flipped = engine.state.objects().get(object).unwrap();
    assert_eq!(initial.role, flipped.role);
    assert_eq!(initial.counters, flipped.counters);
    assert_eq!(initial.location, flipped.location);
    assert_eq!(
        flipped.representation.card_like().unwrap().face.orientation,
        FaceOrientation::Flipped
    );
    let current = engine.current_characteristics(object).unwrap();
    assert_eq!(current.power.unwrap().get(), 3);
    assert_eq!(current.toughness.unwrap().get(), 4);
    let legendary = engine
        .pack
        .catalog()
        .registries
        .supertypes
        .id_for("Legendary")
        .unwrap();
    assert!(current.type_line.supertypes.contains(&legendary));
    assert_eq!(
        engine.rules_query().object_reference_mana_value(&reference),
        Some(mana)
    );
    assert_eq!(mana.get(), 2);
    let key = engine.state.rules_key();
    let mut repeated = Vec::new();
    push_mutation(
        engine.rules_query(),
        &TargetRef::Object(object),
        &mut repeated,
    )
    .unwrap();
    assert!(repeated.is_empty());
    assert_eq!(engine.state.rules_key(), key);
}

pub(crate) fn ordinary_permanent_flips_status_without_inventing_an_alternative_face() {
    let (mut engine, object) = setup(BEARS);
    let initial = engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face
        .clone();
    let mut events = Vec::new();
    push_mutation(
        engine.rules_query(),
        &TargetRef::Object(object),
        &mut events,
    )
    .unwrap();
    apply(&mut engine, events);
    let flipped = &engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .face;
    assert_eq!(flipped.face, initial.face);
    assert_eq!(flipped.orientation, FaceOrientation::Flipped);
}

pub(crate) fn flip_does_not_affect_a_phased_out_or_nonbattlefield_source() {
    let (mut engine, object) = setup(ADEPT);
    let subject = engine.state.objects_mut().get_mut(object).unwrap();
    let ObjectRole::Permanent(permanent) = &mut subject.role else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    let mut events = Vec::new();
    push_mutation(
        engine.rules_query(),
        &TargetRef::Object(object),
        &mut events,
    )
    .unwrap();
    assert!(events.is_empty());
    engine.state.objects_mut().get_mut(object).unwrap().role = ObjectRole::ZoneCard;
    push_mutation(
        engine.rules_query(),
        &TargetRef::Object(object),
        &mut events,
    )
    .unwrap();
    assert!(events.is_empty());
}

#[test]
fn concurrent_flips_do_not_reach_a_returned_incarnation() {
    use crate::game::test_support::move_to_zone;
    use crate::state::ZoneKind;
    let source = include_str!("../../../../fixtures/cards/foundation-flip.jsonl");
    let (mut engine, _, _, subjects, _) = setup_battlefield(
        MatchId([72; 16]),
        &format!("{CARDS}\n{source}"),
        &[ADEPT, ADEPT],
        &[],
    );
    let first = subjects[0];
    let second = subjects[1];
    let role = engine.state.objects().get(first).unwrap().role.clone();
    let lineage = engine
        .state
        .objects()
        .get(first)
        .unwrap()
        .provenance
        .lineage;
    let mut events = Vec::new();
    for subject in [first, second] {
        push_mutation(
            engine.rules_query(),
            &TargetRef::Object(subject),
            &mut events,
        )
        .unwrap();
    }
    assert_eq!(events.len(), 2);
    apply(&mut engine, events);
    move_to_zone(
        &mut engine,
        first,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        100,
    );
    let hand = engine
        .rules_query()
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let hand_card = *hand.last().unwrap();
    move_to_zone(
        &mut engine,
        hand_card,
        ZoneKind::Battlefield,
        None,
        role,
        101,
    );
    let returned = *engine
        .rules_query()
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| {
            engine
                .state
                .objects()
                .get(**object)
                .unwrap()
                .provenance
                .lineage
                == lineage
        })
        .unwrap();
    assert_ne!(first, returned);
    let orientation = |subject| {
        engine
            .state
            .objects()
            .get(subject)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .face
            .orientation
    };
    assert_eq!(orientation(returned), FaceOrientation::Normal);
    assert_eq!(orientation(second), FaceOrientation::Flipped);
    let mut stale = Vec::new();
    push_mutation(engine.rules_query(), &TargetRef::Object(first), &mut stale).unwrap();
    assert!(stale.is_empty());
    let mut fresh = Vec::new();
    push_mutation(
        engine.rules_query(),
        &TargetRef::Object(returned),
        &mut fresh,
    )
    .unwrap();
    assert_eq!(fresh.len(), 1);
    apply(&mut engine, fresh);
    assert_eq!(
        engine
            .current_characteristics(returned)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
}
