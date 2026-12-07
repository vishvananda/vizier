use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::state::{ModeId, ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

const SPELL: &str = "00000000-0000-4000-8000-000000004711";
const LAND: &str = "00000000-0000-4000-8000-000000004712";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000004711","name":"Generic Two Mode Value","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose two —\n• Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\n• Create a 1/1 white Human creature token.\n• Create a Food token."}
{"oracle_id":"00000000-0000-4000-8000-000000004712","name":"Generic Basic Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#;

pub(in crate::game) fn search_checkpoint_resumes_later_mode_once_with_its_own_token() {
    super::draw_tests::run();
    super::planeswalker_damage_tests::thunderbolt_modal_damage_reduces_planeswalker_loyalty();
    let a = PlayerId(1);
    for second in [2, 3] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId(*b"choose-two-mode!"),
            CARDS,
            &[LAND, LAND, SPELL],
            &[LAND, LAND],
            1,
        );
        let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
        let mut driver = Driver::new();
        let MagicOutcome::SuspendedModes(modes) = driver.submit(
            &mut engine,
            a,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        ) else {
            panic!("modes required");
        };
        assert_eq!((modes.minimum, modes.maximum), (2, 2));
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            a,
            modes.choose_modes(vec![ModeId(second), ModeId(1)]).unwrap(),
        );
        driver.pass_holder(&mut engine);
        let outcome = driver.pass_holder(&mut engine);
        let MagicOutcome::SuspendedObjectGroup(search) = outcome else {
            panic!("search required: {outcome:?}");
        };
        assert_eq!((search.minimum, search.maximum), (0, 1));
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .is_empty()
        );
        driver.checkpoint(&engine);
        let land = search.candidates[0];
        driver.commit(&mut engine, a, search.choose(vec![land]).unwrap());
        assert!(engine.stack_objects().is_empty());
        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert_eq!(battlefield.len(), 2);
        let searched = object_in(&engine, None, ZoneKind::Battlefield, LAND);
        let ObjectRole::Permanent(permanent) = &engine.state.objects().get(searched).unwrap().role
        else {
            panic!("land permanent");
        };
        assert!(permanent.tapped);
        let token = battlefield
            .iter()
            .copied()
            .find(|object| *object != searched)
            .unwrap();
        let current = engine.current_characteristics(token).unwrap();
        let expected = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(if second == 2 { "Human" } else { "Food" })
            .unwrap();
        assert_eq!(current.type_line.subtypes, vec![expected]);
        driver.checkpoint(&engine);
    }
}

#[test]
fn mode_local_targets_remain_separate_for_each_selected_occurrence() {
    use crate::state::{StackChoices, TargetGroup, TargetOccurrenceId, TargetRef, TargetSpecId};
    use vizier_core::{ObjectId, PlayerId};
    let opponent = TargetRef::Player(PlayerId(2));
    let creature = TargetRef::Object(ObjectId::from_parts(8, 1));
    let choices = StackChoices {
        modes: vec![ModeId(1), ModeId(2), ModeId(3)],
        target_groups: vec![
            TargetGroup {
                occurrence: TargetOccurrenceId(1),
                restriction: TargetSpecId(1),
                targets: vec![opponent.clone()],
            },
            TargetGroup {
                occurrence: TargetOccurrenceId(2),
                restriction: TargetSpecId(2),
                targets: vec![creature.clone()],
            },
            TargetGroup {
                occurrence: TargetOccurrenceId(3),
                restriction: TargetSpecId(3),
                targets: vec![opponent.clone()],
            },
        ],
        ..StackChoices::default()
    };
    for (offset, occurrence, expected) in
        [(0, 1, opponent.clone()), (1, 2, creature), (2, 3, opponent)]
    {
        let local = super::mode_choices(&choices, offset, 1).unwrap();
        assert_eq!(local.target_groups.len(), 1);
        assert_eq!(
            local.target_groups[0].occurrence,
            TargetOccurrenceId(occurrence)
        );
        assert_eq!(local.target_groups[0].restriction, TargetSpecId(1));
        assert_eq!(local.target_groups[0].targets, [expected]);
        assert_eq!(local.modes, choices.modes);
    }
    let mut malformed = choices;
    malformed.target_groups[0].restriction = TargetSpecId(0);
    assert!(super::mode_choices(&malformed, 0, 1).is_none());
    assert!(super::mode_choices(&StackChoices::default(), usize::MAX, 1).is_none());
}
