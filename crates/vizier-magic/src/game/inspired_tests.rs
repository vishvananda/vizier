use super::*;

pub(super) fn source_untap_requires_a_transition_and_captures_current_controller() {
    const SUBJECT: &str = "00000000-0000-4000-8000-000000009420";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000009420","name":"Generic Inspired Observer","layout":"normal","type_line":"Creature — Wizard","oracle_text":"Inspired — Whenever this creature becomes untapped, you gain 2 life.","power":"2","toughness":"3","keywords":["Inspired"]}"#
    );
    let (mut engine, _, _, first, second) = setup_battlefield(
        MatchId(*b"inspired-observe"),
        &cards,
        &[SUBJECT],
        &[SUBJECT, BEARS],
    );
    let subject = second[0];
    let rules = super::super::command::characteristic_rules(&engine.pack);
    for (object, was_tapped, now_tapped, phased_out, expected) in [
        (subject, true, false, false, 1),
        (subject, false, false, false, 0),
        (subject, false, true, false, 0),
        (subject, true, true, false, 0),
        (subject, true, false, true, 0),
        (second[1], true, false, false, 0),
    ] {
        let ObjectRole::Permanent(permanent) = &engine.state.objects().get(object).unwrap().role
        else {
            panic!("permanent")
        };
        let mut before = permanent.clone();
        before.tapped = was_tapped;
        before.phased_out = phased_out;
        let mut after = before.clone();
        after.tapped = now_tapped;
        engine.state.objects_mut().get_mut(object).unwrap().role =
            ObjectRole::Permanent(after.clone());
        let mut observed = Vec::new();
        super::super::permanent_tap_triggers::collect(
            &engine.state,
            &engine.pack,
            &rules,
            &super::super::permanent_tap_triggers::TapObservation {
                object,
                before: &before,
                after: &after,
                caused_by: engine.state.next_event,
                declaration: false,
                pending: None,
            },
            &mut observed,
        )
        .expect("collect");
        assert_eq!(observed.len(), expected);
        if expected == 1 {
            assert_eq!(observed[0].source, ObjectReference::Live(subject));
            assert_ne!(observed[0].source, ObjectReference::Live(first[0]));
            assert_eq!(observed[0].controller, PlayerId(2));
            assert_eq!(observed[0].captured, [TypedValue::Player(PlayerId(2))]);
            assert!(super::super::trigger_capture_schema::valid(
                &observed[0].ability,
                engine.pack.catalog(),
                &observed[0].captured,
            ));
        }
    }
}
