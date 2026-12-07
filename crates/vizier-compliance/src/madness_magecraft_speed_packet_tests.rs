//! Catalog compositions of existing madness, Magecraft and speed shapes.
//! Owners: `game::madness`, cast target/payment continuations, Magecraft
//! trigger capture, speed designations and conditional ability grants.
//! The set cases cover positive behavior; these counterexamples cover limits,
//! target domains, controller/turn boundaries and duration. Recipient support
//! on the unified integration checkout remains unverified by this packet.
//! This packet changes evidence only and composes the supported shapes above.
//! Source base: 888e891e737a1d79c3818bcfdf324ca35914ba39. Positive IDs:
//! `set.TOR.{basking-rootwalla,violent-eruption,fiery-temper,psychotic-haze}`,
//! `set.EMN.alchemist-s-greeting`, `set.STX.eager-first-year`, and
//! `set.DFT.{burnout-bashtronaut,risen-necroregent}`. Negative fixture variants
//! retain those IDs; creature target proof additionally uses
//! `foundation.effects.fixed_creature_damage{,_rejects_player}`. Every run
//! checks native replay and the `PlayerView` issued action/payment path, including
//! legal prefixes before recipient rejection and the same final observations.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}
const ROOTWALLA: (&str, &str) = case!("TOR/basking-rootwalla");
const ERUPTION: (&str, &str) = (
    include_str!("testdata/violent-eruption-probe.mtg"),
    include_str!("testdata/violent-eruption-probe.check"),
);
const TEMPER: (&str, &str) = case!("TOR/fiery-temper");
const HAZE: (&str, &str) = case!("TOR/psychotic-haze");
const GREETING: (&str, &str) = (
    include_str!("testdata/alchemist-s-greeting-probe.mtg"),
    include_str!("testdata/alchemist-s-greeting-probe.check"),
);
const STUDENT: (&str, &str) = case!("STX/eager-first-year");
const BURNOUT: (&str, &str) = (
    include_str!("testdata/burnout-bashtronaut-probe.mtg"),
    include_str!("testdata/burnout-bashtronaut-probe.check"),
);
const REGENT: (&str, &str) = (
    include_str!("testdata/sets-DFT-risen-necroregent-mutation.mtg"),
    include_str!("testdata/sets-DFT-risen-necroregent-mutation.check"),
);

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Basking Rootwalla",
            "Violent Eruption",
            "Fiery Temper",
            "Psychotic Haze",
            "Alchemist's Greeting",
            "Cinderhaze Wretch",
            "Eager First-Year",
            "Hornet Sting",
            "Scorching Spear",
            "Fork",
            "Urza's Bauble",
            "Burnout Bashtronaut",
            "Risen Necroregent",
            "Forest",
            "Mountain",
            "Plains",
            "Island",
            "Swamp",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "madness-magecraft-speed-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && expected == CaseCategory::Illegal
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            // Admission may reject the illegal last action, but a coverage
            // failure or a failure in its legal prefix is never a pass.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            assert!(!prefix.actions.is_empty());
            let executed = execute_fixture_with_path(
                build_fixture(&prefix, pack.clone()).unwrap(),
                &prefix,
                path,
            )
            .unwrap();
            assert_eq!(executed.report.category, CaseCategory::Legal);
            assert_eq!(executed.report.outcomes.len(), prefix.actions.len());
            assert!(executed.report.replay_checked);
            continue;
        }
        let executed = result.unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
        assert_eq!(
            executed.report.category, expected,
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        let outcomes = &executed.report.outcomes;
        assert_eq!(outcomes.len(), input.actions.len());
        let committed = outcomes.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            outcomes[..committed].iter().all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
            "{path:?}: {:?}",
            executed.report
        );
        if expected == CaseCategory::Legal {
            assert!(executed.report.replay_checked);
        } else {
            assert_eq!(
                outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        }
        outputs.push(serialize_observation(&observe(&executed, &input).unwrap()).unwrap());
    }
    if outputs.len() == 2 {
        assert_eq!(
            outputs[0], outputs[1],
            "native/recipient observations diverged"
        );
    }
    outputs.remove(0)
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &str) {
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn madness_card_cases_cover_alternative_costs_damage_and_declining() {
    for (source, expected) in [ROOTWALLA, ERUPTION, TEMPER, HAZE, GREETING] {
        facts(&run(source, CaseCategory::Legal), expected);
    }
}

pub(crate) fn magecraft_card_case_covers_instant_sorcery_casts_and_copy() {
    facts(&run(STUDENT.0, CaseCategory::Legal), STUDENT.1);
}

pub(crate) fn burnout_card_case_covers_progression_duration_and_double_strike() {
    facts(&run(BURNOUT.0, CaseCategory::Legal), BURNOUT.1);
}

pub(crate) fn regent_card_case_covers_progression_and_zombie() {
    facts(&run(REGENT.0, CaseCategory::Legal), REGENT.1);
}

pub(crate) fn rootwalla_rejects_repeat_even_with_enough_mana() {
    let source = ROOTWALLA
        .0
        .replace("green: 2, black: 1", "green: 4, black: 1");
    facts(
        &run(
            &actions(
                &source,
                "A activate $subject ability printed 1; A activate $subject ability printed 1;",
            ),
            CaseCategory::Illegal,
        ),
        "$subject.power = 3;\n$subject.toughness = 3;",
    );
}

pub(crate) fn eruption_requires_positive_shares_totaling_four() {
    let source = ERUPTION.0.replace(
        "red: 2, colorless: 1, black: 2",
        "red: 4, colorless: 0, black: 1",
    );
    for announcement in [
        "target_group 1 = [$first, B]; divisions 1 = [1, 2];",
        "target_group 1 = [$first, B]; divisions 1 = [4, 0];",
    ] {
        run(
            &actions(
                &source,
                &format!(
                    "A cast $source targeting A;\n\
             A choose for $source choice 0 = $declined;\n\
             A pass priority; B pass priority;\n\
             A choose for $declined choice 0 = [];\n\
             A cast $spell choosing {{ {announcement} }};"
                ),
            )
            .replace("red: 4, colorless: 0", "red: 4, colorless: 1"),
            CaseCategory::Illegal,
        );
    }
    // CR 107.1c allows zero for "any number", even for divided damage.
    facts(
        &run(
            &actions(
                &source,
                "A cast $spell choosing { target_group 1 = []; divisions 1 = []; };",
            ),
            CaseCategory::Legal,
        ),
        "$spell.zone = A.graveyard;\n$first.damage = 0;\n$second.damage = 0;\nB.life = 20;",
    );
}

pub(crate) fn greeting_rejects_player_targets() {
    let source = GREETING.0.replace(
        "red: 1, colorless: 1, black: 2",
        "red: 1, colorless: 4, black: 1",
    );
    run(
        &actions(
            &source,
            "A cast $source targeting A;\n\
         A choose for $source choice 0 = $declined;\n\
         A pass priority; B pass priority;\n\
         A choose for $declined choice 0 = [];\n\
         A cast $spell targeting B;",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn fiery_temper_also_targets_creatures() {
    let source = TEMPER.0.replace(
        "A choose for $spell choice 0 = B;",
        "A choose for $spell choice 0 = $target;",
    );
    facts(
        &run(&source, CaseCategory::Legal),
        "$target.damage = 3;\nB.life = 20;",
    );
}

pub(crate) fn creature_damage_foundation_covers_positive_and_negative_recipient_paths() {
    let positive =
        include_str!("../../../compliance/cases/foundation/05-effects/fixed-creature-damage.mtg");
    facts(
        &run(positive, CaseCategory::Legal),
        "$spell.zone = A.graveyard;\n$target.zone = B.graveyard;\nB.life = 20;",
    );
    let negative = include_str!("testdata/fixed-creature-damage-rejects-player-original.mtg");
    // A legal initial prefix proves recipient export before the bad target.
    let negative = actions(
        negative,
        "A cast @target as $prefix; A cast $spell targeting B;",
    );
    run(&negative, CaseCategory::Illegal);
}

pub(crate) fn greeting_madness_casts_a_sorcery_on_the_opponents_turn() {
    let source = GREETING.0
        .replace("state {", "state {\n  turn { number = 2; active = B; phase = precombat_main; step = none; }\n  priority { holder = B; started_with = B; passed = []; }\n  mana B = { black: 1 };")
        .replace(
            "as $source { owner = A; zone = hand; }",
            "as $source { owner = B; zone = hand; }",
        );
    facts(
        &run(
            &actions(
                &source,
                "B cast $source targeting A;\n\
         A choose for $source choice 0 = $spell;\n\
         B pass priority; A pass priority;\n\
         A choose for $spell choice 0 = $spell;\n\
         A choose for $spell choice 0 = $target;\n\
         A pass priority; B pass priority;",
            ),
            CaseCategory::Legal,
        ),
        "$target.zone = B.graveyard;\n$spell.zone = A.graveyard;\nB.life = 20;",
    );
}

pub(crate) fn magecraft_expires_and_ignores_other_controllers_casts() {
    let opponent = STUDENT.0.replace(
        "as $subject { owner = A; controller = A;",
        "as $subject { owner = A; controller = B;",
    );
    facts(
        &run(
            &actions(&opponent, "A cast \"Hornet Sting\" as $spell targeting B;"),
            CaseCategory::Legal,
        ),
        "$subject.power = 2;\n$subject.toughness = 2;",
    );
    let end_step = STUDENT.0.replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }");
    facts(
        &run(
            &actions(
                &end_step,
                "A cast \"Hornet Sting\" as $spell targeting B; A pass priority; B pass priority;",
            ),
            CaseCategory::Legal,
        ),
        "$subject.power = 2;\n$subject.toughness = 2;\nB.life = 19;",
    );
}

#[test]
fn magecraft_copy_uses_the_copiers_controller() {
    let source = include_str!("testdata/magecraft-copy-controller-original.mtg").replace(
        "card @subject as $subject",
        "card \"Eager First-Year\" as $subject",
    );
    facts(
        &run(&source, CaseCategory::Legal),
        "$subject.power = 4;\n$subject.toughness = 2;",
    );
}

pub(crate) fn burnout_menace_rejects_one_blocker_and_accepts_two() {
    let source = BURNOUT.0.replace("postcombat_main", "precombat_main")
        .replace("state {", "state {\n  card \"Valiant Guard\" as $first { owner = B; controller = B; zone = battlefield; }\n  card \"Valiant Guard\" as $second { owner = B; controller = B; zone = battlefield; }");
    run(
        &actions(
            &source,
            "A attack [$subject] at B hold; B block [$first -> $subject];",
        ),
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(
                &source,
                "A attack [$subject] at B hold; B block [$first -> $subject, $second -> $subject];",
            ),
            CaseCategory::Legal,
        ),
        "$subject.zone = battlefield;\nB.life = 20;",
    );
}

pub(crate) fn speed_cards_have_no_max_speed_bonus_before_four() {
    let burnout = BURNOUT.0.replace("postcombat_main", "precombat_main");
    facts(
        &run(
            &actions(&burnout, "A attack [$subject] at B;"),
            CaseCategory::Legal,
        ),
        "B.life = 19;",
    );
    facts(
        &run(
            &actions(
                REGENT.0,
                "A pass priority; B pass priority; A pass priority; B pass priority;",
            ),
            CaseCategory::Legal,
        ),
        "A.life = 20;\nB.life = 20;",
    );
}

pub(crate) fn burnout_still_has_single_strike_at_speed_three() {
    let body = BURNOUT
        .0
        .split_once("actions {")
        .unwrap()
        .1
        .split_once("  A activate $loss3 ability printed 1 targeting B;")
        .unwrap()
        .0;
    let last_attack = body.rfind("  A attack [] at B;").unwrap();
    let body = format!("{}A attack [$subject] at B;", &body[..last_attack]);
    facts(
        &run(&actions(BURNOUT.0, &body), CaseCategory::Legal),
        "$subject.power = 1;\n$subject.toughness = 1;\nB.life = 17;",
    );
}

pub(crate) fn regent_does_not_create_a_zombie_on_the_opponents_end_step() {
    let source = REGENT
        .0
        .replace("upcoming = [A, A, A, B]", "upcoming = [A, A, B, A]")
        .replace(
            "state {",
            "state {\n  card \"Urza's Bauble\" as $opponent_draw { owner = B; zone = library; }",
        );
    let body = source
        .split_once("actions {")
        .unwrap()
        .1
        .trim_end()
        .strip_suffix('}')
        .unwrap();
    let body = format!(
        "{body}\nA pass priority; B pass priority;\nB attack [] at A;\nB pass priority; A pass priority;\nB pass priority; A pass priority;"
    );
    facts(
        &run(&actions(&source, &body), CaseCategory::Legal),
        REGENT.1,
    );
}
