//! Native recipient-impact review: boast adds `SourceAttackedThisTurn` activation
//! metadata, using the existing attack-history and activation-marker owners.
//! Paired native proofs are the registered foundation.effects.boast_* cases.
//! Recipient support is unverified pending the unified integration report.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};

#[test]
fn boast_proofs_execute_the_ordinary_activation_path() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Mountain", "Plains", "Axgard Braggart"]).unwrap();
    for (source, legal) in [
        (
            include_str!("../../../compliance/cases/foundation/05-effects/boast-untap-counter.mtg"),
            true,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/boast-rejects-second-activation.mtg"
            ),
            false,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/boast-rejects-stale-attack.mtg"
            ),
            false,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/boast-resets-after-new-attack.mtg"
            ),
            true,
        ),
        (
            include_str!("../../../compliance/cases/foundation/05-effects/boast-postcombat.mtg"),
            true,
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/boast-rejects-repeat-after-combat.mtg"
            ),
            false,
        ),
    ] {
        let parsed = parse_input(source, "boast.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let metadata = fixture
            .engine
            .card_pack()
            .catalog()
            .abilities
            .iter()
            .filter_map(|a| a.activation.as_ref())
            .cloned()
            .collect::<Vec<_>>();
        let result = execute_fixture(fixture, &input).unwrap();
        let observation =
            crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        let successful = if legal {
            assert!(result.report.replay_checked);
            &result.report.outcomes[..]
        } else {
            assert_ne!(
                result.report.diagnostic.as_deref(),
                Some("no_priority"),
                "{:?}\n{source}\n{observation}",
                result.report
            );
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                vizier_protocol::vizier::test::compliance::v1::ActionResult::Rejected
            );
            &result.report.outcomes[..input.actions.len() - 1]
        };
        assert!(successful.iter().all(|outcome| matches!(
            outcome.result(),
            vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
        )));
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{:?}\n{metadata:?}\n{observation}",
            result.report
        );
    }
}
