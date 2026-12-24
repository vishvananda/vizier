use super::*;
use crate::game::{
    MagicOutcome,
    test_support::{self, CARDS, setup_battlefield},
};
use crate::state::{RuleTag, RulesSource};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000009501";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009501","name":"Generic Day Initiator","layout":"normal","mana_cost":"{0}","type_line":"Creature — Wizard","power":"2","toughness":"3","oracle_text":"If it's neither day nor night, it becomes day as this creature enters.\nWhenever day becomes night or night becomes day, draw a card."}"#;

pub(crate) fn entry_precedes_zone_change_and_requires_face_up_entry_from_neither() {
    let (mut engine, _, _, first, _) = setup_battlefield(
        MatchId([95; 16]),
        &format!("{CARDS}\n{SOURCE}"),
        &[SUBJECT],
        &[],
    );
    assert_eq!(engine.active_game().day_night, DayNight::Day);
    let subject = engine.state.objects().get(first[0]).unwrap().clone();
    let mut object = subject.clone();
    for before in [DayNight::Neither, DayNight::Day, DayNight::Night] {
        engine
            .state
            .instances
            .get_mut(subject.game)
            .unwrap()
            .day_night = before;
        let event = MagicEventKind::ObjectCreated {
            object: Box::new(object.clone()),
            placement: crate::state::RegionPlacement::Top,
        };
        let expected = (before == DayNight::Neither).then_some(MagicEventKind::DayNightChanged {
            game: subject.game,
            before,
            after: DayNight::Day,
        });
        assert_eq!(before_entry(&engine.state, &engine.pack, &event), expected);
    }
    engine
        .state
        .instances
        .get_mut(subject.game)
        .unwrap()
        .day_night = DayNight::Neither;
    object.location = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let event = MagicEventKind::ObjectCreated {
        object: Box::new(object.clone()),
        placement: crate::state::RegionPlacement::Top,
    };
    assert_eq!(before_entry(&engine.state, &engine.pack, &event), None);
    object = subject;
    let crate::state::Representation::CardLike(card) = &mut object.representation else {
        panic!("card");
    };
    card.face.face_down = Some(RuleTag(707));
    let event = MagicEventKind::ObjectCreated {
        object: Box::new(object),
        placement: crate::state::RegionPlacement::Top,
    };
    assert_eq!(before_entry(&engine.state, &engine.pack, &event), None);
    // An unchanged permanent is not an entry, even with this ability present.
    assert_eq!(
        crate::game::day_night::synchronize(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules
        )
        .unwrap(),
        Vec::new()
    );
}

pub(crate) fn each_real_transition_draws_once_for_both_controllers_and_survives_roots() {
    for (before, after) in [
        (DayNight::Day, DayNight::Night),
        (DayNight::Night, DayNight::Day),
        (DayNight::Neither, DayNight::Day),
    ] {
        let (mut engine, _, mut driver, _, _) = setup_battlefield(
            MatchId([96; 16]),
            &format!("{CARDS}\n{SOURCE}"),
            &[SUBJECT],
            &[SUBJECT],
        );
        let game = engine.state.root_game;
        engine.state.instances.get_mut(game).unwrap().day_night = before;
        engine.initial_state = crate::game::share_state(engine.state.clone());
        engine.batches.clear();
        engine.idempotency.clear();
        let hands = [PlayerId(1), PlayerId(2)].map(|p| {
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(p)))
                .len()
        });
        test_support::assert_recipient_roots(&engine);
        let result = engine.commit(
            crate::game::MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(960),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(730)),
            vec![MagicEventKind::DayNightChanged {
                game,
                before,
                after,
            }],
        );
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        test_support::assert_recipient_roots(&engine);
        let changed = before != DayNight::Neither;
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Stack, None))
                .len(),
            if changed { 2 } else { 0 }
        );
        driver.checkpoint(&engine);
        if changed {
            driver.resolve(&mut engine);
            driver.resolve(&mut engine);
        }
        for (i, p) in [PlayerId(1), PlayerId(2)].into_iter().enumerate() {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(p)))
                    .len(),
                hands[i] + usize::from(changed)
            );
        }
        test_support::assert_recipient_roots(&engine);
    }
}

#[path = "day_night_view_tests.rs"]
mod views;

pub(crate) fn assertions() {
    entry_precedes_zone_change_and_requires_face_up_entry_from_neither();
    each_real_transition_draws_once_for_both_controllers_and_survives_roots();
    views::issued_cast_payment_entry_and_transition_roundtrip_for_both_recipients();
}
