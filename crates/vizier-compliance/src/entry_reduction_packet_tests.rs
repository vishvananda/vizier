//! Recipient impact: the assigned cards compose existing entry-target, temporary
//! pump, flash, flying, time-counter and warp shapes; no representation changes.
//! Owners: `compiler_triggers` (entry/alliance), compiler composite keywords,
//! content `rules_text` and MTG counter-removal/warp scheduling.
//! Positive/negative proof:
//! `foundation.effects.entry_opponent_reduction_variants` /
//! `foundation.effects.entry_opponent_reduction_reject_controller` and
//! `foundation.effects.entry_opponent_reduction_reject_artifact`;
//! `foundation.effects.alliance_source_counter` /
//! `foundation.effects.alliance_near_misses`;
//! `foundation.vanishing.lifetime` / `foundation.vanishing.opponent_upkeep`;
//! `foundation.casting.warp_later_turn_recast` /
//! `foundation.casting.warp_same_turn_rejected`.
//! The tests observe initial, target-choice, resolution, cleanup and exile
//! boundaries natively. Recipient support remains unverified pending an exact
//! source-bound integration report; native evidence is not `PlayerView` admission.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}

const FAERIE: &str = include_str!("testdata/faerie-duelist-probe.mtg");
const ELDER: &str = include_str!("testdata/humbling-elder-probe.mtg");
const GIGAPEDE: &str = include_str!("testdata/ambush-gigapede-probe.mtg");
const GOLEM: &str = source!("FUT/soultether-golem");
const CRYOLOGIST: &str = include_str!("testdata/sinister-cryologist-probe.mtg");

fn session(names: &[&str]) -> impl FnMut(&str, CaseCategory) -> String {
    let mut names = names.to_vec();
    names.extend([
        "Grizzly Bears",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Sol Ring",
        "Urza's Bauble",
    ]);
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, expected| {
        let parsed = parse_input(source, "entry-reduction-packet.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut fixture = build_fixture(&input, pack).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(
            executed.report.category, expected,
            "{:?}\n{source}",
            executed.report
        );
        assert_eq!(executed.report.outcomes.len(), input.actions.len());
        let prior = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..prior]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{:?}",
            executed.report
        );
        if expected == CaseCategory::Illegal {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            return String::new();
        }
        assert!(executed.report.replay_checked);
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
    }
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn before(source: &str, action: &str) -> String {
    format!("{}\n}}\n", source.split_once(action).unwrap().0)
}

fn append(source: &str, actions: &str) -> String {
    format!(
        "{}\n{actions}\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

fn entry(source: &str) -> String {
    if source == FAERIE {
        before(source, "  B attack")
    } else if source == CRYOLOGIST {
        before(source, "  A attack")
    } else {
        source.to_owned()
    }
}

pub(crate) fn entry_reductions_have_exact_amounts_and_opponent_creature_targets() {
    let mut run = session(&[
        "Faerie Duelist",
        "Humbling Elder",
        "Ambush Gigapede",
        "Sinister Cryologist",
    ]);
    facts(&run(FAERIE, CaseCategory::Legal), &["$target.power = 3;"]);
    for (source, power, toughness, source_power, source_toughness) in [
        (FAERIE, 1, 3, 1, 2),
        (ELDER, 1, 3, 1, 2),
        (GIGAPEDE, 1, 1, 6, 2),
        (CRYOLOGIST, 0, 3, 2, 3),
    ] {
        let source = entry(source);
        let output = run(&source, CaseCategory::Legal);
        facts(
            &output,
            &[
                &format!("$target.power = {power};"),
                &format!("$target.toughness = {toughness};"),
                &format!("$subject.power = {source_power};"),
                &format!("$subject.toughness = {source_toughness};"),
            ],
        );
        // Ownership is irrelevant: the target's current controller is what matters.
        run(
            &source.replace(
                "owner = B; controller = B; zone = battlefield",
                "owner = A; controller = B; zone = battlefield",
            ),
            CaseCategory::Legal,
        );
        let pending = before(&source, "  A choose for $subject");
        run(
            &append(&pending, "  A choose for $subject choice 0 = $subject;"),
            CaseCategory::Illegal,
        );
        let artifact = pending.replace(
            "state {",
            "state {\n  card \"Urza's Bauble\" as $artifact { owner = B; controller = B; zone = battlefield; }",
        );
        run(
            &append(&artifact, "  A choose for $subject choice 0 = $artifact;"),
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn each_canonical_reduction_expires_at_cleanup_and_gigapede_can_kill() {
    let mut run = session(&[
        "Faerie Duelist",
        "Humbling Elder",
        "Ambush Gigapede",
        "Sinister Cryologist",
        "Doomed Necromancer",
        "Vulshok Berserker",
    ]);
    for source in [FAERIE, ELDER, GIGAPEDE, CRYOLOGIST] {
        let mut source = entry(source)
            .replace(
                "state {",
                "state {\n  card \"Doomed Necromancer\" as $returner { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }\n  card \"Swamp\" as $payment { owner = A; controller = A; zone = battlefield; }",
            )
            .replace("phase = precombat_main; step = none", "phase = ending; step = end")
            .replace("controller = A; zone = hand", "controller = A; zone = graveyard");
        let cast = source
            .lines()
            .find(|line| line.contains("A cast $subject"))
            .unwrap()
            .to_owned();
        source = source.replace(
            &cast,
            "  A activate $payment ability printed 1;\n  A activate $returner ability printed 1 targeting $subject hold;",
        );
        let passes = if source.contains("active = B;") {
            "  B pass priority; A pass priority;"
        } else {
            "  A pass priority; B pass priority;"
        };
        facts(
            &run(&append(&source, passes), CaseCategory::Legal),
            &["$target.power = 3;", "$target.toughness = 3;"],
        );
    }
    let lethal = GIGAPEDE.replace(
        "card \"Barbarian Horde\" as $target",
        "card \"Vulshok Berserker\" as $target",
    );
    facts(
        &run(&lethal, CaseCategory::Legal),
        &[
            "$target.zone = B.graveyard;",
            "$subject.zone = battlefield;",
        ],
    );
}

pub(crate) fn soultether_counts_only_other_controlled_creatures_and_each_own_upkeep() {
    let mut run = session(&[
        "Soultether Golem",
        "Urza's Bauble",
        "Dwarven Trader",
        "Spectral Sailor",
    ]);
    for (source, count) in [
        (
            before(GOLEM, "  A cast \"Urza's Bauble\" as $noncreature"),
            1,
        ),
        (before(GOLEM, "  A cast $other"), 1),
        (before(GOLEM, "  A cast \"Dwarven Trader\" as $second"), 2),
        (before(GOLEM, "  A attack []"), 3),
        (before(GOLEM, "  B attack []"), 3),
        (before(GOLEM, "  A attack [$subject]"), 2),
    ] {
        facts(
            &run(&source, CaseCategory::Legal),
            &[
                "$subject.zone = battlefield;",
                &format!("$subject.counter[\"time\"] = {count};"),
            ],
        );
    }
    // Observe the second upkeep separately, before the final sacrifice.
    let (first, rest) = GOLEM.split_once("  A attack [$subject]").unwrap();
    let second = format!(
        "{first}  A attack [$subject]{}\n}}\n",
        rest.split_once("  A attack [$subject]").unwrap().0
    );
    facts(
        &run(&second, CaseCategory::Legal),
        &[
            "$subject.zone = battlefield;",
            "$subject.counter[\"time\"] = 1;",
        ],
    );
    let final_state = run(GOLEM, CaseCategory::Legal);
    facts(&final_state, &["$subject.zone = A.graveyard;"]);
    assert!(!final_state.contains("$subject.counter[\"time\"]"));
}

pub(crate) fn cryologist_warp_exiles_at_end_step_recasts_later_and_does_not_repeat() {
    let mut run = session(&["Sinister Cryologist"]);
    facts(
        &run(&entry(CRYOLOGIST), CaseCategory::Legal),
        &["$subject.zone = battlefield;", "$target.power = 0;"],
    );
    let postcombat = before(CRYOLOGIST, "  B attack");
    facts(
        &run(&postcombat, CaseCategory::Legal),
        &[
            "$subject.zone = battlefield;",
            "turn.phase = postcombat_main;",
        ],
    );
    let end_step = append(&postcombat, "  A pass priority; B pass priority;");
    facts(
        &run(&end_step, CaseCategory::Legal),
        &[
            "$subject.zone = battlefield;",
            "turn.phase = ending;",
            "turn.step = end;",
        ],
    );
    let resolved = append(&end_step, "  A pass priority; B pass priority;");
    facts(
        &run(&resolved, CaseCategory::Legal),
        &[
            "$subject.zone = exile;",
            "$target.power = 0;",
            "turn.step = end;",
            "stack.objects = [];",
        ],
    );
    let exiled = before(CRYOLOGIST, "  A activate $ring");
    facts(
        &run(&exiled, CaseCategory::Legal),
        &["$subject.zone = exile;", "$target.power = 3;"],
    );
    facts(
        &run(CRYOLOGIST, CaseCategory::Legal),
        &["$subject.zone = battlefield;", "$target.power = 0;"],
    );
    // The later ordinary cast creates no second delayed warp exile.
    facts(
        &run(
            &append(
                CRYOLOGIST,
                "  A attack [] at B;\n  A pass priority; B pass priority;\n  A pass priority; B pass priority;",
            ),
            CaseCategory::Legal,
        ),
        &["$subject.zone = battlefield;", "$target.power = 3;"],
    );
    let warp_from_exile = CRYOLOGIST.replace(
        "A cast $subject as $again hold;",
        "A cast $subject as $again hold choosing { mode_group 1 = [mode 2]; };",
    );
    let through_cast = before(&warp_from_exile, "  A cast $subject as $again");
    run(
        &append(
            &through_cast,
            "  A cast $subject as $again hold choosing { mode_group 1 = [mode 2]; };",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn faerie_flying_refuses_ground_blockers_and_accepts_reach() {
    let mut run = session(&["Faerie Duelist", "Hill Giant", "Giant Spider"]);
    let setup = FAERIE
        .split_once("actions {")
        .unwrap()
        .0
        .replace("active = B", "active = A")
        .replace(
            "holder = A; started_with = B; passed = [B]",
            "holder = A; started_with = A; passed = []",
        )
        .replace(
            "controller = A; zone = hand",
            "controller = A; zone = battlefield; controlled_since = before_current_turn",
        )
        .replace("Scion of Ugin", "Hill Giant");
    let attacks = format!(
        "{setup}actions {{\n  A attack [$subject] at B hold;\n  B block [$target -> $subject];\n}}\n"
    );
    run(&attacks, CaseCategory::Illegal);
    run(
        &attacks.replace("Hill Giant", "Giant Spider"),
        CaseCategory::Legal,
    );
}
