//! Protection from artifacts uses the existing protection owner, typed static
//! restrictions and source characteristics. Native and recipient executions
//! cover both allowed actions and rejection, attachment changes and resolution.
//! Base: fe43f79c468a49c1c6c6342a9d17517802a268b3. The new representation is
//! `RestrictionKind::ProtectionFromArtifacts`; source characteristics, issued
//! targets/payments and continuations use their existing owners. The `PlayerView`
//! adapter wire-round-trips both recipients and checks independent roots at
//! each action boundary, including last-known sources and attachment changes.
//! These tests certify this checkout; unified integration admission is unverified.
use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutionPath, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! case {
    ($slug:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/artifact-protection-",
                $slug,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/artifact-protection-",
                $slug,
                ".check"
            )),
        )
    };
}
const COMBAT: &[(&str, &str)] = &[
    case!("prevents-colorless-damage"),
    case!("prevents-colored-damage"),
    case!("allows-nonartifact-damage"),
    case!("rejects-blocker"),
    case!("allows-nonartifact-blocker"),
    case!("last-known-source"),
];
const TARGETS: &[(&str, &str)] = &[
    case!("rejects-target"),
    case!("allows-nonartifact-target"),
    case!("rejects-equipment-target"),
    case!("rejects-aura-target"),
    case!("allows-untargeted-destruction"),
];
const ATTACHMENTS: &[(&str, &str)] = &[case!("detaches-equipment"), case!("detaches-aura")];

fn verify(compiler: &CasePackCompiler, source: &str, expected: &str, path: ExecutionPath) {
    let parsed = parse_input(source, "artifact-protection.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let legal = expected.starts_with("legal;");
    if !legal && path == ExecutionPath::PlayerView {
        let mut prefix = input.clone();
        prefix.actions.pop();
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &prefix, path)
                .unwrap();
        assert_eq!(result.report.category, CaseCategory::Legal);
        assert_eq!(result.report.outcomes.len(), prefix.actions.len());
        assert!(result.report.replay_checked);
    }
    let fixture = build_fixture(&input, pack).unwrap();
    let result = match execute_fixture_with_path(fixture, &input, path) {
        Ok(result) => result,
        Err(error) => {
            assert!(
                !legal && path == ExecutionPath::PlayerView,
                "{source}\n{error:?}"
            );
            assert_eq!(
                error.kind(),
                ComplianceErrorKind::RecipientRejected,
                "{error:?}"
            );
            return;
        }
    };
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{path:?}: {source}\n{:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    for outcome in &result.report.outcomes[..input.actions.len() - 1] {
        assert_eq!(
            outcome.result(),
            ActionResult::Committed,
            "{:?}",
            result.report
        );
    }
    assert_eq!(
        result.report.outcomes.last().unwrap().result(),
        if legal {
            ActionResult::Committed
        } else {
            ActionResult::Rejected
        }
    );
    if legal {
        assert!(result.report.replay_checked);
        let observation = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for assertion in expected.lines().skip(1).filter(|line| !line.is_empty()) {
            assert!(
                observation.lines().any(|line| line == assertion),
                "{path:?}: {assertion}\n{observation}"
            );
        }
    }
}

fn compiler() -> CasePackCompiler {
    CasePackCompiler::new().unwrap()
}

#[test]
fn artifact_protection_agrees_through_native_and_recipient_boundaries() {
    let compiler = compiler();
    for (source, expected) in COMBAT.iter().chain(TARGETS).chain(ATTACHMENTS) {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            verify(&compiler, source, expected, path);
        }
    }
    canonical_exemplars_obey_the_protection_rules(&compiler);
}

fn canonical_exemplars_obey_the_protection_rules(compiler: &CasePackCompiler) {
    let cards = [
        (
            "Yavimaya Scion",
            "6e06b5cc-444c-49c9-b08a-81ef8d97c9ab",
            4,
            4,
        ),
        (
            "Tel-Jilad Chosen",
            "de6854d1-bdb0-4b9a-b442-08d4d90a538d",
            2,
            1,
        ),
        (
            "Tel-Jilad Outrider",
            "d83d784e-e95b-48a1-9b4a-362f4fccc529",
            3,
            1,
        ),
        (
            "Nacatl Savage",
            "475412c9-8960-4085-bd8f-5f8a7c7485b9",
            2,
            1,
        ),
    ];
    // A matching artifact cannot target/block/attach, and cannot deal damage;
    // the paired fixture controls separately exercise nonartifact sources.
    for (_, oracle_id, power, toughness) in cards {
        for (source, expected) in [COMBAT[0], COMBAT[1], COMBAT[3], TARGETS[0], TARGETS[2]] {
            let protected = source
                .lines()
                .find_map(|line| {
                    let (reference, _) = line
                        .trim_start()
                        .strip_prefix("card ")?
                        .split_once(" as $protected ")?;
                    Some(reference)
                })
                .expect("printed protection subject");
            let changed_source = source.replace(
                &format!("card {protected} as $protected"),
                &format!("card oracle \"{oracle_id}\" as $protected"),
            );
            let expected = expected
                .replace(
                    "$protected.power = 3;",
                    &format!("$protected.power = {power};"),
                )
                .replace(
                    "$protected.toughness = 4;",
                    &format!("$protected.toughness = {toughness};"),
                );
            for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                verify(compiler, &changed_source, &expected, path);
            }
        }
    }
}
