use crate::{
    CaseCategory, ExecutedFixture, build_fixture, compile_fixture_pack, elaborate_input,
    execute_fixture, parse_input,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! foundation_case {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/OGW/",
            $name,
            ".mtg"
        ))
    };
}

fn run(pack: &vizier_magic::CardPack, source: &str, rejected: bool) -> ExecutedFixture {
    let parsed = parse_input(source, "devoid-activation.mtg").unwrap();
    let input = elaborate_input(parsed, pack).unwrap();
    let mut fixture = build_fixture(&input, pack.clone()).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}",
        result.report
    );
    assert!(
        result.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| outcome.result() == proto::ActionResult::Committed)
    );
    if !rejected {
        assert!(result.report.replay_checked);
    }
    result
}

fn stats(result: &ExecutedFixture, alias: &str) -> (i64, i64) {
    let value = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects[alias])
        .unwrap();
    (value.power.unwrap().get(), value.toughness.unwrap().get())
}

pub(crate) fn pumps_and_granted_menace_expire_after_checkpoint_restore(
    pack: &vizier_magic::CardPack,
) {
    let source = foundation_case!("devoid-pumps-expire");
    let before_cleanup = format!("{}}}\n", source.split("  A pass priority;").next().unwrap());
    let active = run(pack, &before_cleanup, false);
    let menace = active
        .fixture
        .engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Menace")
        .unwrap();
    assert_eq!(stats(&active, "shrieker"), (4, 2));
    assert_eq!(stats(&active, "maw"), (4, 3));
    assert_eq!(stats(&active, "drone"), (3, 4));
    assert!(
        active
            .fixture
            .engine
            .current_characteristics(active.fixture.objects["shrieker"])
            .unwrap()
            .keywords
            .contains(&menace)
    );
    let expired = run(
        pack,
        &source.replace("  A pass priority;", "  checkpoint;\n  A pass priority;"),
        false,
    );
    assert_eq!(stats(&expired, "shrieker"), (3, 2));
    assert_eq!(stats(&expired, "maw"), (2, 5));
    assert_eq!(stats(&expired, "drone"), (2, 2));
    assert!(
        !expired
            .fixture
            .engine
            .current_characteristics(expired.fixture.objects["shrieker"])
            .unwrap()
            .keywords
            .contains(&menace)
    );
}

pub(crate) fn paid_activations_resolve_before_menace_or_repeat_rejection() {
    let parsed = parse_input(
        foundation_case!("shrieker-rejects-single-blocker"),
        "menace.mtg",
    )
    .unwrap();
    let pack = compile_fixture_pack(&parsed).unwrap();
    let pack = &pack;
    let menace = run(
        pack,
        foundation_case!("shrieker-rejects-single-blocker"),
        true,
    );
    assert_eq!(stats(&menace, "shrieker"), (5, 2));
    let repeat = run(pack, foundation_case!("drone-rejects-repeat"), true);
    assert_eq!(stats(&repeat, "drone"), (3, 4));
    assert_eq!(stats(&repeat, "other"), (3, 4));
    let queued = foundation_case!("drone-rejects-repeat")
        .replace(
            "  A activate $drone ability printed 2;",
            "  A activate $drone ability printed 2 hold;",
        )
        .replace("  A activate $other ability printed 2;\n", "");
    let result = run(pack, &queued, true);
    assert_eq!(stats(&result, "drone"), (2, 2));
}

#[test]
fn temporary_devoid_pumps_survive_checkpoint_and_expire() {
    let source = foundation_case!("devoid-pumps-expire");
    let parsed = parse_input(source, "devoid-pumps-expire.mtg").unwrap();
    let pack = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Kozilek's Shrieker",
        "Maw of Kozilek",
        "Stalking Drone",
    ])
    .unwrap()
    .compile_fixture(&parsed)
    .unwrap();
    pumps_and_granted_menace_expire_after_checkpoint_restore(&pack);
}
