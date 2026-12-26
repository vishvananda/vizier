use super::{life_gain_prohibition, trigger_life};
use crate::game::test_support::{CARDS, assert_recipient_roots, setup_two_creatures};
use crate::state::{
    DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind, ObjectReference,
};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn prohibition_applies_to_both_players_ordered_changes_lifelink_and_raw_events() {
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f903","name":"Generic Gain Ban","layout":"normal","type_line":"Creature","oracle_text":"Players can't gain life.","power":"1","toughness":"5"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f904","name":"Generic Lifelinker","layout":"normal","type_line":"Creature","oracle_text":"Lifelink","power":"2","toughness":"3"}"#
    );
    let (engine, _, _, _, lifelinker) = setup_two_creatures(
        MatchId(*b"life-gain-ban-01"),
        &cards,
        "00000000-0000-4000-8000-00000000f903",
        "00000000-0000-4000-8000-00000000f904",
    );
    assert_recipient_roots(&engine);
    let query = engine.rules_query();
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(trigger_life::change(query, player, 3), Ok(None));
        let loss = trigger_life::change(query, player, -4).unwrap().unwrap();
        assert!(
            matches!(loss, MagicEventKind::LifeChanged { before, after, .. }
            if before.get() == 20 && after.get() == 16)
        );
        assert_eq!(
            trigger_life::change_after(query, [&loss].into_iter(), player, 4),
            Ok(None)
        );
        let raw = MagicEventKind::LifeChanged {
            game: query.address().game,
            player,
            before: 20.into(),
            after: 24.into(),
        };
        assert_eq!(life_gain_prohibition::allowed(query, &raw), Ok(false));
        assert_eq!(life_gain_prohibition::allowed(query, &loss), Ok(true));
    }
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: vec![DamageSourceAssignment {
            source: ObjectReference::Live(lifelinker),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: query.address().game,
                player: PlayerId(1),
                amount: 2.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: vec![],
    };
    assert!(
        super::damage_life_gain::gain_events(&engine.state, engine.query_environment(), &damage)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn prohibition_precedes_additive_modifiers_and_overflow() {
    use crate::game::test_support::setup_battlefield;
    const BAN: &str = "00000000-0000-4000-8000-00000000f903";
    const MODIFIER: &str = "00000000-0000-4000-8000-00000000f905";
    let cards = format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f903","name":"Generic Gain Ban","layout":"normal","type_line":"Enchantment","oracle_text":"Players can't gain life."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000f905","name":"Generic Gain Increase","layout":"normal","type_line":"Enchantment","oracle_text":"If you would gain life, you gain that much life plus 1 instead."}"#,
    );
    let (engine, _, _, _, _) = setup_battlefield(
        MatchId(*b"gain-ban-modify1"),
        &cards,
        &[BAN, MODIFIER],
        &[MODIFIER],
    );
    assert_recipient_roots(&engine);
    for player in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            trigger_life::change(engine.rules_query(), player, i64::MAX),
            Ok(None)
        );
        assert_eq!(
            trigger_life::change(engine.rules_query(), player, 1),
            Ok(None)
        );
        assert!(
            matches!(trigger_life::change(engine.rules_query(), player, -1),
            Ok(Some(MagicEventKind::LifeChanged { before, after, .. })) if before.get() == 20 && after.get() == 19)
        );
    }
}
