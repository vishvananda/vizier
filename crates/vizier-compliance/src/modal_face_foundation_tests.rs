//! Face-dependent compiler, payment, and entry proofs with hypothetical cards.

use crate::{CaseCategory, CasePackCompiler, ExecutionPath};

#[test]
fn modal_faces_keep_their_own_costs_entry_abilities_and_colors() {
    let compiler = CasePackCompiler::for_oracle_sources(include_str!(
        "../../../fixtures/cards/foundation-modal-dfc.jsonl"
    ))
    .unwrap();
    macro_rules! fixture {
        ($name:literal) => {
            (
                $name,
                include_str!(concat!("testdata/modal-dfc-", $name, ".mtg")),
                include_str!(concat!("testdata/modal-dfc-", $name, ".check")),
            )
        };
    }
    for (name, source, check) in [
        fixture!("front-entry-replacement"),
        fixture!("back-creature"),
        fixture!("back-entry-trigger"),
        fixture!("back-instant"),
        fixture!("back-variable-spell"),
        fixture!("face-local-devoid"),
        fixture!("payable-back-face"),
    ] {
        let parsed = crate::parse_input(source, name).unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let observations = [ExecutionPath::Native, ExecutionPath::PlayerView].map(|path| {
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(
                executed.report.category,
                CaseCategory::Legal,
                "{name} {path:?}: {:?}",
                executed.report
            );
            assert!(executed.report.replay_checked, "{name} {path:?}");
            crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap()
        });
        assert_eq!(observations[0], observations[1], "{name}");
        for expected in check.lines() {
            assert!(
                observations[0].lines().any(|line| line == expected),
                "{name}: missing {expected}\n{}",
                observations[0]
            );
        }
    }
}
