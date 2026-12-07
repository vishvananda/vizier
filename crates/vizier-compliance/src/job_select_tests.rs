//! CR 702.182 recipient proof: the Magic keyword owner composes existing token
//! creation and Equipment attachment, without new state or wire facts. Both
//! recipients are exported and round-tripped at every action boundary; the
//! independent recipient root is rebuilt, including issued equip/payment actions.
use crate::{
    CaseCategory, ExecutionPath, build_fixture, elaborate_input, execute_fixture_with_path,
    parse_input,
};

macro_rules! foundation {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/05-effects/job-select-",
            $name,
            ".mtg"
        ))
    };
}

fn pack(
    input: &vizier_protocol::vizier::test::compliance::v1::ComplianceInput,
) -> vizier_magic::CardPack {
    super::CasePackCompiler::for_oracle_sources(super::foundation_exemplars::JOB_SELECT_EXEMPLARS)
        .unwrap()
        .compile_fixture(input)
        .unwrap()
}

fn run(source: &str, check: &str) -> vizier_magic::MagicEngine {
    let mut native = None;
    let mut native_engine = None;
    let mut parsed = parse_input(source, "job-select-proof.mtg").unwrap();
    parsed
        .header
        .as_mut()
        .unwrap()
        .tags
        .push("boundary:recipient-root-order".to_owned());
    let pack = pack(&parsed);
    let input = elaborate_input(parsed, &pack).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let executed = execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{:?}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        assert!(executed.report.replay_checked);
        if path == ExecutionPath::Native {
            native_engine = Some(executed.fixture.engine.clone());
        }
        let observed = crate::observe(&executed, &input).unwrap();
        // Cross-path agreement includes tokens, attachment-derived stats and types.
        let text = crate::serialize_observation(&observed).unwrap();
        for assertion in check.lines().filter(|line| !line.is_empty()) {
            if let Some(alias) = assertion.strip_suffix(".zone = absent;") {
                assert!(
                    !text
                        .lines()
                        .any(|line| line.starts_with(&format!("{alias}."))),
                    "{path:?}: unexpected {alias}\n{text}"
                );
            } else {
                assert!(
                    text.lines().any(|line| line == assertion),
                    "{path:?}: missing {assertion}\n{text}"
                );
            }
        }
        if let Some(native) = &native {
            assert_eq!(&text, native);
        } else {
            native = Some(text);
        }
    }
    native_engine.unwrap()
}

pub(crate) fn entry_survives_both_recipient_roots() {
    run(
        foundation!("entry"),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/05-effects/job-select-entry.check"
        )),
    );
}

#[test]
fn hypothetical_multiple_job_select_triggers_equip_the_last_hero() {
    let engine = run(
        include_str!("testdata/job-select-multiple.mtg"),
        include_str!("testdata/job-select-multiple.check"),
    );
    // Portable token aliases are arena-ordered, so prove the final attachment's
    // chronological destination from the committed creation events as well.
    let tokens = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            vizier_magic::state::MagicEventKind::ObjectCreated { object, .. }
                if object.is_token() =>
            {
                Some(object.id)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 2);
    let attachments = engine
        .state()
        .relations()
        .iter()
        .filter(|(_, relation)| relation.kind == vizier_magic::state::RelationKind::Attachment)
        .collect::<Vec<_>>();
    assert_eq!(attachments.len(), 1);
    assert_eq!(
        attachments[0].1.to,
        vizier_magic::state::RelationEndpoint::Object(tokens[1])
    );
}

pub(crate) fn departed_source_and_missing_keyword_survive_both_recipient_roots() {
    let engine = run(
        include_str!("testdata/job-select-original/job-select-source-reentered.mtg"),
        include_str!("testdata/job-select-original/job-select-source-reentered.check"),
    );
    let tokens = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            vizier_magic::state::MagicEventKind::ObjectCreated { object, .. }
                if object.is_token() =>
            {
                Some(object.id)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 2);
    let attachments = engine
        .state()
        .relations()
        .iter()
        .filter(|(_, relation)| relation.kind == vizier_magic::state::RelationKind::Attachment)
        .collect::<Vec<_>>();
    assert_eq!(attachments.len(), 1);
    assert_eq!(
        attachments[0].1.to,
        vizier_magic::state::RelationEndpoint::Object(tokens[0]),
        "the departed trigger must not reattach the new Equipment to its token"
    );
    run(
        foundation!("source-gone"),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/05-effects/job-select-source-gone.check"
        )),
    );
    run(
        include_str!("testdata/job-select-original/job-select-no-keyword.mtg"),
        include_str!("testdata/job-select-original/job-select-no-keyword.check"),
    );
}

pub(crate) fn monk_fist_entry_and_equip_use_issued_recipient_actions() {
    run(
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/FIN/monk-s-fist.mtg"
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/FIN/monk-s-fist.check"
        )),
    );
}

#[test]
fn printed_reentered_equipment_and_missing_keyword_replay_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/job-select-source-reentered", 0),
        ("foundation/05-effects/job-select-no-keyword", 0),
    ]);
}
