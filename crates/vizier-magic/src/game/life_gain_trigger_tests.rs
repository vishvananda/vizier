use super::*;
use crate::game::test_support::{BEARS, CARDS, setup_two_creatures};
use vizier_core::MatchId;

pub(in crate::game) fn gain_observations_use_controller_and_do_not_match_losses() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000001a23";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001a23","name":"Generic Life Observer","layout":"normal","mana_cost":"{W}","type_line":"Creature — Cat","oracle_text":"Whenever you gain life, put a +1/+1 counter on this creature.","power":"2","toughness":"3"}"#
    );
    let (engine, _, _, source, _) =
        setup_two_creatures(MatchId(*b"gain-trigger0001"), &cards, SUBJECT, BEARS);
    let mut output = Vec::new();
    collect_gain((&engine).into(), PlayerId(2), EventSeq(1), &mut output).unwrap();
    collect(
        (&engine).into(),
        PlayerId(1),
        3.into(),
        EventSeq(2),
        &mut output,
    )
    .unwrap();
    collect(
        (&engine).into(),
        PlayerId(1),
        0.into(),
        EventSeq(3),
        &mut output,
    )
    .unwrap();
    assert!(output.is_empty());
    collect_gain((&engine).into(), PlayerId(1), EventSeq(4), &mut output).unwrap();
    assert_eq!(output.len(), 1);
    assert_eq!(output[0].source, ObjectReference::Live(source));
    assert_eq!(output[0].controller, PlayerId(1));
    assert_eq!(output[0].caused_by, EventSeq(4));
    assert!(output[0].captured.is_empty());
    collect_gain((&engine).into(), PlayerId(1), EventSeq(5), &mut output).unwrap();
    assert_eq!(output.len(), 2);
}

pub(in crate::game) fn simultaneous_lifelink_sources_produce_separate_gains() {
    use crate::game::test_support::setup_battlefield;
    use crate::state::{DamageEvent, DamageRecipient, DamageSourceAssignment, MagicEventKind};
    const LINKER: &str = "00000000-0000-4000-8000-000000001a24";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001a24","name":"Generic Life Striker","layout":"normal","mana_cost":"{W}","type_line":"Creature — Cat","oracle_text":"Lifelink","keywords":["Lifelink"],"power":"3","toughness":"3"}"#
    );
    let (engine, _, _, sources, _) = setup_battlefield(
        MatchId(*b"gain-source00001"),
        &cards,
        &[LINKER, LINKER],
        &[BEARS],
    );
    let damage = DamageEvent {
        results: Vec::new(),
        assignments: [(0_usize, 2_i64), (1, 3), (0, 1)]
            .into_iter()
            .map(|(index, amount)| DamageSourceAssignment {
                source: ObjectReference::Live(sources[index]),
                combat: true,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: engine.state.active_flow_address().game,
                    player: PlayerId(2),
                    amount: amount.into(),
                }],
            })
            .collect(),
        prevention: Vec::new(),
    };
    let events = crate::game::damage_life_gain::gain_events(
        &engine.state,
        engine.query_environment(),
        &damage,
    )
    .unwrap();
    assert!(matches!(&events[..], [
        MagicEventKind::LifeChanged { player: PlayerId(1), before: first_before, after: first_after, .. },
        MagicEventKind::LifeChanged { player: PlayerId(1), before: second_before, after: second_after, .. },
    ] if first_before.get() == 20 && first_after.get() == 23 && second_before.get() == 23 && second_after.get() == 26));
}
