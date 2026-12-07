//! Parsed attachment rules execute through both recipients.
const CASES: &[(&[u8], &str)] = &[
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-parasitic-implant.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-parasitic-implant.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes-rejects-block.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes-rejects-block.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-verdant-embrace.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-verdant-embrace.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-animal-friend.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-animal-friend.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-animal-friend-host-leaves.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-animal-friend-host-leaves.check")),
        (include_bytes!("../../../compliance/cases/foundation/05-effects/aura-enchant-creature-rejects-artifact.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/aura-enchant-creature-rejects-artifact.check")),
    (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-parasitic-implant-host-leaves.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-parasitic-implant-host-leaves.check")),
    (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-parasitic-implant-opponent-upkeep.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-parasitic-implant-opponent-upkeep.check")),
    (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes-aura-leaves.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-sleep-with-the-fishes-aura-leaves.check")),
    (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-animal-friend-alone.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-animal-friend-alone.check")),
    (include_bytes!("../../../compliance/cases/foundation/05-effects/attached-token-verdant-embrace-two-grants.mtg").as_slice(), include_str!("../../../compliance/cases/foundation/05-effects/attached-token-verdant-embrace-two-grants.check")),
 ];

fn run(cases: &[(&[u8], &str)]) {
    let sources = cases.iter().map(|(source, _)| *source).collect::<Vec<_>>();
    let mut execute =
        crate::adapter::fixture_session_for_sources(&sources).expect("foundation pack");
    let mut failures = Vec::new();
    for (index, (source, check)) in cases.iter().copied().enumerate() {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source, "attached-token-review", path);
            let output = String::from_utf8_lossy(&result.output);
            let expected = u8::from(check.trim_start().starts_with("illegal"));
            if result.code != expected {
                failures.push(format!(
                    "case {index} {path:?}: code {} != {expected}: {output}",
                    result.code
                ));
                continue;
            }
            for fact in check
                .lines()
                .filter(|line| !line.is_empty() && *line != "illegal;")
            {
                if !output.contains(fact) {
                    failures.push(format!("case {index} {path:?}: missing {fact}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

pub(crate) fn sacrifice_and_token_use_aura_controller() {
    run(&CASES[0..1]);
}

pub(crate) fn entry_tap_untap_suppression_and_unblockable_fish_are_paired() {
    run(&CASES[1..3]);
}

pub(crate) fn granted_upkeep_uses_creature_controller_on_both_upkeeps() {
    run(&CASES[3..4]);
}

pub(crate) fn attack_counters_count_other_auras_and_equipment() {
    run(&CASES[4..5]);
}

pub(crate) fn attack_counters_survive_host_departure() {
    run(&CASES[5..6]);
}

#[test]
fn enchant_rejects_noncreatures() {
    run(&CASES[6..7]);
}

pub(crate) fn sacrifice_still_creates_when_the_creature_leaves() {
    run(&CASES[7..8]);
}

pub(crate) fn sacrifice_does_not_trigger_on_opponents_upkeep() {
    run(&CASES[8..9]);
}

pub(crate) fn entry_token_survives_its_aura() {
    run(&CASES[9..10]);
}

pub(crate) fn attachment_counter_grant_excludes_only_itself() {
    run(&CASES[10..11]);
}

pub(crate) fn identical_upkeep_grants_each_trigger_on_both_upkeeps() {
    run(&CASES[11..12]);
}
