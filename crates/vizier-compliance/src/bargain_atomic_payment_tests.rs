//! Refused elections cannot commit a partial sacrifice or mana payment.
#[test]
fn refused_bargain_payments_leave_committed_resources_unchanged() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Island", "Forest", "Swamp", "Plains", "Mountain",
    ])
    .expect("compiler");
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/02-casting/bargain-rejects-nontoken-creature.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/bargain-missing-sacrifice.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/bargain-cannot-remove-colored-cost.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/02-casting/bargain-declined-insufficient-mana.mtg"
        ),
    ] {
        let parsed = crate::parse_input(source, "atomic bargain").expect("parse");
        let pack = compiler.compile_fixture(&parsed).expect("Oracle compile");
        let input = crate::elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = crate::build_fixture(&input, pack).expect("fixture");
        let before = fixture.engine.serialization_record().state;
        let executed = crate::execute_fixture(fixture, &input).expect("execute refusal");
        assert_eq!(executed.report.category, crate::CaseCategory::Illegal);
        assert_eq!(executed.fixture.engine.serialization_record().state, before);
    }
}

#[test]
fn bargain_entry_payment_is_local_to_each_cast_and_incarnation() {
    let source =
        include_str!("../../../compliance/cases/foundation/02-casting/bargain-entry-paid.mtg");
    let source = source
        .replace(
            "mana A = { colorless: 3, black: 2 };",
            "mana A = { colorless: 10, black: 7 };",
        )
        .replace(
            "state {",
            r#"state {
  card oracle "90ecd452-333a-43b0-be08-a61f3779b3bd" as $other { owner = A; zone = hand; }
  card oracle "938b4e2c-88d9-4637-bc00-e228920c9a78" as $removal { owner = A; zone = hand; }
  card oracle "bb95db4d-5017-4121-bf79-d68476602d8c" as $returner { owner = A; zone = hand; }
"#,
        );
    let header = source.split_once("actions {").expect("actions").0;
    let source = format!(
        "{header}actions {{
  A cast $subject choosing {{ choice 0 = true; sacrifice = $payment; }};
  A cast $other;
  A cast $removal targeting $subject;
  A cast $returner targeting $subject;
}}"
    );
    let mut compiler = crate::adapter::fixture_session_for_sources(&[source.as_bytes()])
        .expect("focused Oracle compiler");
    let mut observations = Vec::new();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = compiler(source.as_bytes(), "bargain-incarnation.mtg", path);
        let facts = String::from_utf8(result.output).expect("facts");
        assert_eq!(result.code, 0, "{path:?}: {facts}");
        for expected in [
            "A.life = 23;",
            "B.life = 17;",
            "$subject.zone = battlefield;",
            "$other.zone = battlefield;",
            "$payment.zone = A.graveyard;",
        ] {
            assert!(
                facts.lines().any(|line| line == expected),
                "{path:?}: missing {expected}: {facts}"
            );
        }
        observations.push(facts);
    }
    assert_eq!(observations[0], observations[1]);
}
