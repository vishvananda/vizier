use vizier_core::{MatchId, ObjectId, PlayerId};

use crate::CardPack;
use crate::game::{
    MagicEngine, MagicOutcome,
    test_support::{self, Driver},
};
use crate::state::{
    Duration, MagicEventKind, ObjectReference, RegionPlacement, RelationEndpoint, RelationKind,
    RelationState, RuleTag, RulesSource, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

fn object_in_hand(engine: &MagicEngine, player: PlayerId, name: &str) -> ObjectId {
    let definition = engine.pack.id_for_name(name).unwrap();
    engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("card in opening hand")
}

pub(super) fn return_includes_foreign_owned_and_colorless_attached_auras() {
    let rows = format!(
        "{}\n{}\n{}",
        test_support::CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000941","name":"Generic White Aura","layout":"normal","mana_cost":"{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1.","keywords":["Enchant"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000942","name":"Generic Colorless Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/+1.","keywords":["Enchant"]}"#,
    );
    let pack = CardPack::from_json_lines(&rows).expect("card pack");
    let name = |name| pack.id_for_name(name).expect("definition");
    let decks = [
        (
            PlayerId(1),
            vec![
                name("Generic White Aura"),
                name("Forest"),
                name("Forest"),
                name("Forest"),
                name("Forest"),
            ],
        ),
        (
            PlayerId(2),
            vec![
                name("Grizzly Bears"),
                name("Generic Colorless Aura"),
                name("Forest"),
                name("Forest"),
                name("Forest"),
            ],
        ),
    ];
    let mut engine =
        MagicEngine::new_with_opening_hands(MatchId([95; 16]), [96; 32], pack, decks, 5).unwrap();
    let target = object_in_hand(&engine, PlayerId(2), "Grizzly Bears");
    let white_aura = object_in_hand(&engine, PlayerId(1), "Generic White Aura");
    let colorless_aura = object_in_hand(&engine, PlayerId(2), "Generic Colorless Aura");
    let batch_requests = [
        (target, PlayerId(1)),
        (white_aura, PlayerId(1)),
        (colorless_aura, PlayerId(1)),
    ]
    .into_iter()
    .map(|(object, controller)| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::super::actions::permanent(controller, engine.state.next_timestamp, false),
        )
    })
    .collect::<Vec<_>>();
    let batch = engine.zone_batch(&batch_requests).unwrap();
    let successor = |object| {
        batch
            .transitions
            .iter()
            .find(|transition| transition.old_object == object)
            .expect("zone transition")
            .successors[0]
            .object
            .id
    };
    let target = successor(target);
    let white_aura = successor(white_aura);
    let colorless_aura = successor(colorless_aura);
    let relation_ids = engine
        .state
        .relations()
        .next_ids_with_limit(2, super::super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .unwrap();
    let driver = Driver::new();
    let mut events = vec![MagicEventKind::ZoneChanged(batch)];
    for (aura, id) in [white_aura, colorless_aura].into_iter().zip(relation_ids) {
        events.push(MagicEventKind::RelationCreated(RelationState {
            id,
            game: engine.state.root_game,
            kind: RelationKind::Attachment,
            from: RelationEndpoint::Object(aura),
            to: RelationEndpoint::Object(target),
            source: RulesSource::Object(ObjectReference::Live(aura)),
            created_at: engine.state.next_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(aura)),
        }));
    }
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(997)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    let requests = super::prepare_all(&engine, &crate::state::TargetRef::Object(target)).unwrap();
    let mut moved = requests
        .iter()
        .map(|request| request.object)
        .collect::<Vec<_>>();
    moved.sort_unstable();
    let mut expected = vec![target, white_aura, colorless_aura];
    expected.sort_unstable();
    assert_eq!(moved, expected);
    for request in &requests {
        let owner = engine.owner(request.object).expect("object owner");
        let ZoneDestination::Move { location, .. } = &request.destination else {
            panic!("return destination must be a zone move");
        };
        assert_eq!(*location, engine.location(ZoneKind::Hand, Some(owner)));
    }
}
