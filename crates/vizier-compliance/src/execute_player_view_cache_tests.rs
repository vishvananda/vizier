use super::*;

const SOURCE: &str = include_str!("../../../compliance/cases/sets/ICE/lim-dul-s-hex.mtg");

#[test]
fn checked_observations_reuse_only_the_current_position() {
    let fixture = crate::player_view_sequence_tests::ready(SOURCE);
    let engine = fixture.engine;
    let mut boundary = Boundary::new(ExecutionPath::PlayerView, &engine, true).unwrap();
    let first = boundary.observe(&engine).unwrap();
    assert!(Arc::ptr_eq(&first, &boundary.observe(&engine).unwrap()));
    assert_eq!(
        first.len(),
        engine.players().len(),
        "every viewer was checked"
    );
    assert!(Arc::ptr_eq(
        &first,
        &boundary.observe(&engine.clone()).unwrap()
    ));

    // A distinct trusted fixture can have the same revision and content.
    // Changing no command counters must still invalidate the observation.
    let changed_source = SOURCE.replace("state {", "state { player A { life = 19; }");
    let mut changed = crate::player_view_sequence_tests::ready(&changed_source).engine;
    assert_eq!(
        changed.card_pack().canonical_hash(),
        engine.card_pack().canonical_hash()
    );
    assert_eq!(changed.state().revision(), engine.state().revision());
    let second = boundary.observe(&changed).unwrap();
    assert!(!Arc::ptr_eq(&first, &second));
    let mut fresh = Boundary::new(ExecutionPath::PlayerView, &changed, true).unwrap();
    assert_eq!(*second, *fresh.observe(&changed).unwrap());

    let actor = second
        .values()
        .next()
        .unwrap()
        .view()
        .priority
        .holder
        .unwrap();
    let meta = Driver::meta(&changed, actor, ClientCommandId(901));
    boundary
        .submit(&mut changed, meta, MagicCommand::PassPriority)
        .unwrap();
    let after = boundary.observe(&changed).unwrap();
    assert!(!Arc::ptr_eq(&second, &after));
    assert_eq!(*after, *fresh.observe(&changed).unwrap());
    assert!(Arc::ptr_eq(&after, &boundary.observe(&changed).unwrap()));
}

#[test]
fn pending_payment_and_rejected_binding_require_checked_observations() {
    let mut engine = crate::player_view_sequence_tests::ready(SOURCE).engine;
    let mut boundary = Boundary::new(ExecutionPath::PlayerView, &engine, true).unwrap();
    for command_id in 902..934 {
        if engine.pending_payment().is_some() {
            break;
        }
        let before = boundary.observe(&engine).unwrap();
        let actor = before
            .values()
            .next()
            .unwrap()
            .view()
            .priority
            .holder
            .unwrap();
        let meta = Driver::meta(&engine, actor, ClientCommandId(command_id));
        boundary
            .submit(&mut engine, meta, MagicCommand::PassPriority)
            .unwrap();
        let after = boundary.observe(&engine).unwrap();
        assert!(!Arc::ptr_eq(&before, &after));
        // Retain projection history: a brand-new projection can legitimately
        // assign different handles to the objects entering the stack.
        boundary.observation = None;
        let uncached = boundary.observe(&engine).unwrap();
        assert!(!Arc::ptr_eq(&after, &uncached));
        assert_eq!(*after, *uncached);
    }
    let actor = engine
        .pending_payment()
        .expect("the upkeep payment choice")
        .player;
    let before = boundary.observe(&engine).unwrap();
    assert!(before.get(&actor).unwrap().view().payment.is_some());
    let record = engine.serialization_record();
    let meta = Driver::meta(&engine, actor, ClientCommandId(934));
    assert!(
        boundary
            .submit(&mut engine, meta, MagicCommand::PassPriority)
            .is_err()
    );
    assert_eq!(
        engine.serialization_record(),
        record,
        "binding refused dispatch"
    );
    assert!(boundary.observation.is_none());
    let after = boundary.observe(&engine).unwrap();
    assert!(!Arc::ptr_eq(&before, &after));
    boundary.observation = None;
    let uncached = boundary.observe(&engine).unwrap();
    assert_eq!(*after, *uncached);
}
