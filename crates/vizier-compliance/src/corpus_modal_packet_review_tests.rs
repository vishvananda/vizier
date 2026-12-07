//! Counterexamples for the packet's existing typed shapes; no representation changes.
//! Native proof only: recipient support remains unverified by this review.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const GUARDS: &str = include_str!("../../../compliance/cases/sets/GTC/basilica-guards.mtg");
const ABOMINATION: &str =
    include_str!("../../../compliance/cases/sets/ROE/phantasmal-abomination.mtg");
const CASUALTIES: &str = include_str!("../../../compliance/cases/sets/WAR/casualties-of-war.mtg");
const COMMAND: &str = include_str!("../../../compliance/cases/sets/DTK/kolaghan-s-command.mtg");
const FOLLY: &str = include_str!("../../../compliance/cases/sets/FDN/seeker-s-folly.mtg");
// The individual color probes mutate the hypothetical spell cost.
const BANNER: &str = include_str!("testdata/patchwork-banner-synthetic-color-payments.mtg");

fn compiler(names: &[&str]) -> CasePackCompiler {
    let mut names = names.to_vec();
    names.extend(["Plains", "Island", "Swamp", "Mountain", "Forest"]);
    CasePackCompiler::for_named_cards(&names).unwrap()
}

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn run(compiler: &CasePackCompiler, source: &str, legal: bool) -> String {
    let parsed = parse_input(source, "corpus-modal-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let result = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    if legal {
        assert!(result.report.replay_checked);
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| {
                    matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    )
                })
        );
        String::new()
    }
}

pub(crate) fn assert_packet_behavior() {
    modal_return_then_discard_reconstructs_both_recipients();
    printed_defenders_cannot_attack();
    modal_cardinality_and_opponent_restrictions();
    banner_makes_each_color_and_pays_its_tap_cost();
}

fn modal_return_then_discard_reconstructs_both_recipients() {
    let mut execute = crate::adapter::fixture_session_for_sources(&[COMMAND.as_bytes()]).unwrap();
    let native = execute(
        COMMAND.as_bytes(),
        "modal-return-discard.mtg",
        crate::ExecutionPath::Native,
    );
    let recipient = execute(
        COMMAND.as_bytes(),
        "modal-return-discard.mtg",
        crate::ExecutionPath::PlayerView,
    );
    for result in [&native, &recipient] {
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let output = String::from_utf8_lossy(&result.output);
        for expected in
            include_str!("../../../compliance/cases/sets/DTK/kolaghan-s-command.check").lines()
        {
            assert!(
                output.lines().any(|line| line == expected),
                "missing {expected}\n{output}"
            );
        }
    }
    assert_eq!(recipient.output, native.output);
}

fn printed_defenders_cannot_attack() {
    let compiler = compiler(&[
        "Basilica Guards",
        "Shock",
        "Wall of Ice",
        "Phantasmal Abomination",
        "Prodigal Sorcerer",
        "Giant Growth",
    ]);
    for (source, alias) in [(GUARDS, "guards"), (ABOMINATION, "defender")] {
        run(
            &compiler,
            &with_actions(source, &format!("A attack [${alias}] at B hold;")),
            false,
        );
    }
}

fn modal_cardinality_and_opponent_restrictions() {
    let compiler = compiler(&["Casualties of War", "Kolaghan's Command", "Seeker's Folly"]);
    for (source, actions) in [
        (CASUALTIES, "A cast $spell choosing { mode_group 1 = []; };"),
        (
            CASUALTIES,
            "A cast $spell choosing { mode_group 1 = [mode 1, mode 1]; target_group 1 = [$artifact]; target_group 2 = [$single_artifact]; };",
        ),
        (
            COMMAND,
            "A cast $first choosing { mode_group 1 = [mode 1]; target_group 1 = [$returned]; };",
        ),
        (
            COMMAND,
            "A cast $first choosing { mode_group 1 = [mode 1, mode 2, mode 3]; target_group 1 = [$returned]; target_group 2 = [B]; target_group 3 = [$artifact]; };",
        ),
        (
            FOLLY,
            "A cast $discard_spell choosing { mode_group 1 = [mode 1]; target_group 1 = [A]; };",
        ),
    ] {
        run(&compiler, &with_actions(source, actions), false);
    }
}

fn banner_makes_each_color_and_pays_its_tap_cost() {
    let compiler = compiler(&["Patchwork Banner"]);
    for color in ["white", "blue", "black", "red", "green"] {
        let source = BANNER
            .replace("colored green 1", &format!("colored {color} 1"))
            .replace("producing green", &format!("producing {color}"));
        let output = run(&compiler, &source, true);
        for fact in [
            "$banner.tapped = true;",
            "$payment.zone = A.graveyard;",
            "A.life = 22;",
        ] {
            assert!(output.contains(fact), "missing {fact}\n{output}");
        }
        let actions = source.split_once("actions {").unwrap().1;
        let actions = actions.rsplit_once('}').unwrap().0;
        run(
            &compiler,
            &with_actions(
                &source,
                &format!("{actions} A activate $banner ability printed 3 producing {color};"),
            ),
            false,
        );
    }
}
