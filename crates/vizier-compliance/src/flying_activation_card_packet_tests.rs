//! Exact Oracle cards compose existing combat predicates, tap costs, temporary
//! effects, any-target damage and Adventure/divided-damage continuations.
//! Recipient impact: existing per-face keywords now survive the optional
//! Adventure catalog section. No new view vocabulary, visibility or action.
//! Owners: `compiler_face_name`, `catalog_builder_transform_faces`,
//! `rules_text::render`, `rules_text::adventure_render`, combat target queries
//! and existing Adventure casting. Paired native/recipient tests below cover
//! initial roots, issued choices, payment, resolution, exile/recast and cleanup.
//! Catalog roundtrip/refusal proof is in the compiler and gift-marker regressions; each
//! rejection checks that its setup committed first. Canonical positive IDs are
//! the eight set cases below; negative proof derives from those same sources.
//! Unified integration admission remains unverified by this local packet.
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
const ADVOCATE: (&str, &str) = (
    include_str!("testdata/sets-UDS-serra-advocate-mutation.mtg"),
    include_str!("testdata/sets-UDS-serra-advocate-mutation.check"),
);
const PAGE: (&str, &str) = (
    include_str!("testdata/sets-USG-angelic-page-mutation.mtg"),
    include_str!("testdata/sets-USG-angelic-page-mutation.check"),
);
const MOTH: (&str, &str) = (
    include_str!("testdata/sets-CHK-kabuto-moth-mutation.mtg"),
    include_str!("testdata/sets-CHK-kabuto-moth-mutation.check"),
);
const DANCER: (&str, &str) = (
    include_str!("testdata/sets-TMP-wind-dancer-mutation.mtg"),
    include_str!("testdata/sets-TMP-wind-dancer-mutation.check"),
);
const MAWCOR: (&str, &str) = case!("TMP/mawcor");
const FAERIES: (&str, &str) = case!("ULG/thornwind-faeries");
const DRAGON: (&str, &str) = case!("CLB/amethyst-dragon-explosive-crystal");
const SUNCHASER: (&str, &str) = case!("BNG/impetuous-sunchaser");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Serra Advocate",
            "Angelic Page",
            "Kabuto Moth",
            "Wind Dancer",
            "Mawcor",
            "Thornwind Faeries",
            "Amethyst Dragon // Explosive Crystal",
            "Dawn Gryff",
            "Grappling Sundew",
            "Seagraf Skaab",
            "Horned Turtle",
            "Lure",
            "Impetuous Sunchaser",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "flying-activation-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut fixture = build_fixture(&input, pack.clone()).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let result = execute_fixture_with_path(fixture, &input, path);
        if let Err(error) = &result
            && path == ExecutionPath::PlayerView
            && expected == CaseCategory::Illegal
            && error.kind() == crate::ComplianceErrorKind::RecipientRejected
        {
            // Recipient admission may refuse an illegal action before the
            // engine diagnostic. Prove that the entire prefix worked on both
            // paths; vocabulary/export/budget failures are never accepted.
            assert_prefix(&input, &pack, source);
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
            outcomes[..committed].iter().all(|outcome| {
                matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )
            }),
            "{path:?}: {:?}",
            executed.report
        );
        if expected == CaseCategory::Illegal {
            assert_eq!(
                outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        } else {
            assert!(executed.report.replay_checked);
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
fn assert_prefix(input: &proto::ComplianceInput, pack: &vizier_magic::CardPack, source: &str) {
    let mut prefix = input.clone();
    prefix.actions.pop().unwrap();
    if prefix.actions.is_empty() {
        prefix.actions = parse_input(&actions(source, "A pass priority;"), "initial-root.mtg")
            .unwrap()
            .actions;
    }
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&prefix, pack.clone()).unwrap(), &prefix, path)
                .unwrap();
        assert_eq!(executed.report.category, CaseCategory::Legal);
        assert_eq!(executed.report.outcomes.len(), prefix.actions.len());
        assert!(executed.report.replay_checked);
        outputs.push(serialize_observation(&observe(&executed, &prefix).unwrap()).unwrap());
    }
    assert_eq!(outputs[0], outputs[1]);
}
fn extra_state(source: &str, extra: &str) -> String {
    source.replace("\n}\n\nactions {", &format!("\n{extra}\n}}\n\nactions {{"))
}
fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn canonical_cards_match_checks_through_both_recipients_and_replay() {
    for (source, check) in [
        ADVOCATE, PAGE, MOTH, DANCER, MAWCOR, FAERIES, DRAGON, SUNCHASER,
    ] {
        let output = run(source, CaseCategory::Legal);
        for line in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            facts(&output, &[line]);
        }
    }
}

pub(crate) fn combat_pumps_enforce_attacking_or_blocking_and_allow_either_controller() {
    for (source, bonus, base) in [(ADVOCATE.0, 2, 2), (PAGE.0, 1, 1)] {
        run(
            &actions(
                source,
                "A activate $subject ability printed 2 targeting $attacker;",
            ),
            CaseCategory::Illegal,
        );
        for target in ["$subject", "B"] {
            run(
                &actions(
                    source,
                    &format!(
                        "A attack [$attacker] at B hold;\nA activate $subject ability printed 2 targeting {target};"
                    ),
                ),
                CaseCategory::Illegal,
            );
        }
        let defending = source.replace("active = A;", "active = B;").replace(
            "as $attacker { owner = A; controller = A;",
            "as $attacker { owner = B; controller = B;",
        );
        let body = "B attack [$attacker] at A hold;\nA block [$subject -> $attacker];\nB pass priority;\nA activate $subject ability printed 2 targeting $subject;";
        let output = run(&actions(&defending, body), CaseCategory::Legal);
        facts(
            &output,
            &[
                &format!("$subject.power = {};", base + bonus),
                &format!("$subject.toughness = {};", base + bonus),
                "$subject.tapped = true;",
            ],
        );
        let output = run(
            &actions(
                &defending,
                "B attack [$attacker] at A hold;\nB pass priority;\nA activate $subject ability printed 2 targeting $attacker;",
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                &format!("$attacker.power = {};", 1 + bonus),
                &format!("$attacker.toughness = {};", 1 + bonus),
            ],
        );
    }
}

pub(crate) fn temporary_pumps_expire_and_tap_costs_require_a_ready_source() {
    for target in ["$subject", "$attacker"] {
        let opposing = MOTH.0.replace(
            "as $attacker { owner = A; controller = A;",
            "as $attacker { owner = B; controller = B;",
        );
        let output = run(
            &actions(
                &opposing,
                &format!("A activate $subject ability printed 2 targeting {target};"),
            ),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                &format!("{target}.power = 2;"),
                &format!(
                    "{target}.toughness = {};",
                    if target == "$subject" { 4 } else { 3 }
                ),
                "$subject.tapped = true;",
            ],
        );
    }
    run(
        &actions(MOTH.0, "A activate $subject ability printed 2 targeting B;"),
        CaseCategory::Illegal,
    );
    for (source, bonus) in [(ADVOCATE.0, 2), (PAGE.0, 1), (MOTH.0, 1)] {
        let prefix = if source == MOTH.0 {
            ""
        } else {
            "A attack [$attacker] at B hold;\n"
        };
        let marker = "as $subject { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }";
        let restricted = source.replace(marker, "as $subject { owner = A; controller = A; zone = battlefield; tapped = true; controlled_since = before_current_turn; }");
        assert_ne!(restricted, source);
        run(
            &actions(
                &restricted,
                &format!("{prefix}A activate $subject ability printed 2 targeting $attacker;"),
            ),
            CaseCategory::Illegal,
        );
        let fresh = extra_state(
            &source.replace(
                marker,
                "as $subject { owner = A; controller = A; zone = hand; }",
            ),
            "  mana A = { white: 1, colorless: 3 };",
        );
        run(
            &actions(
                &fresh,
                &format!(
                    "A cast $subject;\n{prefix}A activate $subject ability printed 2 targeting $attacker;"
                ),
            ),
            CaseCategory::Illegal,
        );
        run(
            &actions(
                source,
                &format!(
                    "{prefix}A activate $subject ability printed 2 targeting $attacker;\nA activate $subject ability printed 2 targeting $attacker;"
                ),
            ),
            CaseCategory::Illegal,
        );
        let combat = if source == MOTH.0 {
            "A attack [$attacker] at B hold;\n"
        } else {
            ""
        };
        let source = extra_state(
            source,
            "  card \"Forest\" as $draw { owner = B; zone = library; }",
        );
        let body = format!(
            "{prefix}A activate $subject ability printed 2 targeting $attacker hold;\nA pass priority;\nB pass priority;\n{combat}B block [];\nB attack [] at A;"
        );
        let output = run(&actions(&source, &body), CaseCategory::Legal);
        facts(
            &output,
            &[
                "$attacker.power = 1;",
                "$attacker.toughness = 1;",
                &format!("B.life = {};", 19 - bonus),
            ],
        );
    }
}

pub(crate) fn intrinsic_flying_rejects_ground_but_accepts_flying_and_reach() {
    for (source, _) in [ADVOCATE, PAGE, MOTH, DANCER, MAWCOR, FAERIES] {
        let source = actions(
            source,
            "A attack [$subject] at B hold;\nB block [$blocker -> $subject];",
        );
        let blocker = source
            .lines()
            .find(|line| line.trim_start().starts_with("card ") && line.contains(" as $blocker {"));
        for (name, expected) in [
            ("Seagraf Skaab", CaseCategory::Illegal),
            ("Dawn Gryff", CaseCategory::Legal),
            ("Grappling Sundew", CaseCategory::Legal),
        ] {
            let placement = format!(
                "  card \"{name}\" as $blocker {{ owner = B; controller = B; zone = battlefield; }}"
            );
            let variant = match blocker {
                Some(line) => source.replacen(line, &placement, 1),
                None => extra_state(&source, &placement),
            };
            run(&variant, expected);
        }
    }
}

pub(crate) fn wind_dancer_flying_expires_and_can_target_opposing_or_self_creatures() {
    let output = run(
        &actions(
            DANCER.0,
            "A activate $subject ability printed 2 targeting $blocker;\nA pass priority;\nB pass priority;",
        ),
        CaseCategory::Legal,
    );
    facts(&output, &["$subject.tapped = true;", "$blocker.power = 1;"]);
    // A ground creature can block the opposing creature only before it gains
    // flying. Keep the turn fixed so this observes the grant before cleanup.
    let ground_blocker = r#"card "Seagraf Skaab" as $blocker"#;
    assert!(DANCER.0.contains(ground_blocker));
    let defending = DANCER.0.replace("active = A;", "active = B;").replace(
        &format!("{ground_blocker} {{"),
        &format!("{ground_blocker} {{ controlled_since = before_current_turn;"),
    );
    run(
        &actions(
            &defending,
            "B attack [$blocker] at A hold;\nA block [$target -> $blocker];",
        ),
        CaseCategory::Legal,
    );
    run(
        &actions(
            &defending,
            "B pass priority;\nA activate $subject ability printed 2 targeting $blocker;\nB attack [$blocker] at A hold;\nA block [$target -> $blocker];",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            DANCER.0,
            "A activate $subject ability printed 2 targeting $subject;",
        ),
        CaseCategory::Legal,
    );
    run(
        &actions(
            DANCER.0,
            "A activate $subject ability printed 2 targeting B;",
        ),
        CaseCategory::Illegal,
    );
    let source = extra_state(
        DANCER.0,
        "  card \"Forest\" as $draw { owner = B; zone = library; }",
    );
    let body = "A activate $subject ability printed 2 targeting $target;\nA pass priority;\nB pass priority;\nA attack [$target] at B hold;\nB block [$blocker -> $target];";
    run(&actions(&source, body), CaseCategory::Illegal);
    let next_turn = "A activate $subject ability printed 2 targeting $target;\nA pass priority;\nB pass priority;\nA attack [] at B;\nB attack [$blocker] at A hold;\nA block [$target -> $blocker];";
    run(
        &actions(&source, next_turn).replace(ground_blocker, r#"card "Dawn Gryff" as $blocker"#),
        CaseCategory::Illegal,
    );
    // After cleanup the target is ground again. It can still block a ground
    // attacker, while the flying attacker above cannot be blocked by it.
    run(&actions(&source, next_turn), CaseCategory::Legal);
}

pub(crate) fn pingers_cover_all_admitted_any_target_domains_and_pay_each_tap() {
    for (source, _) in [MAWCOR, FAERIES] {
        let source = source.replace("state {", "definitions {\ncard @target { name = \"Generic Damage Target\"; types = [creature]; power = 1; toughness = 5; }\ncard @walker { name = \"Generic Loyalty Target\"; types = [planeswalker]; loyalty = 7; }\n}\nstate {");
        let source = extra_state(
            &source,
            "  card @target as $target { owner = B; controller = B; zone = battlefield; }\n  card @walker as $walker { owner = B; controller = B; zone = battlefield; }\n  card \"Forest\" as $land { owner = B; controller = B; zone = battlefield; }",
        );
        for (target, fact) in [
            ("A", "A.life = 19;"),
            ("B", "B.life = 19;"),
            ("$target", "$target.damage = 1;"),
            ("$walker", "$walker.counter[\"loyalty\"] = 6;"),
        ] {
            let output = run(
                &actions(
                    &source,
                    &format!(
                        "A activate $subject ability printed 2 targeting {target};\nA pass priority;\nB pass priority;"
                    ),
                ),
                CaseCategory::Legal,
            );
            facts(&output, &[fact, "$subject.tapped = true;"]);
        }
        run(
            &actions(
                &source,
                "A activate $subject ability printed 2 targeting $land;",
            ),
            CaseCategory::Illegal,
        );
        run(
            &actions(
                &source,
                "A activate $subject ability printed 2 targeting B;\nA activate $subject ability printed 2 targeting B;",
            ),
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn adventure_divisions_exile_permission_and_haste_are_exact() {
    let adventure = actions(
        DRAGON.0,
        "A cast $subject choosing { mode_group 1 = [mode 2]; target_group 1 = [$target, B]; divisions 1 = [3, 1]; };",
    );
    let output = run(&adventure, CaseCategory::Legal);
    facts(
        &output,
        &[
            "$subject.zone = exile;",
            "$target.damage = 3;",
            "B.life = 19;",
        ],
    );
    for (before, after) in [
        ("[3, 1]", "[2, 1]"),
        ("[3, 1]", "[4, 1]"),
        ("[3, 1]", "[4, 0]"),
        ("[3, 1]", "[4]"),
        ("[$target, B]", "[$target, $target]"),
    ] {
        run(&adventure.replace(before, after), CaseCategory::Illegal);
    }
    let zero = adventure
        .replace("[$target, B]", "[]")
        .replace(" divisions 1 = [3, 1];", "");
    facts(
        &run(&zero, CaseCategory::Legal),
        &["$subject.zone = exile;", "B.life = 20;"],
    );
    // Main-face casting from exile consumes the permission; recasting the
    // Adventure itself there is not permitted.
    let recast = actions(
        DRAGON.0,
        "A cast $subject choosing { mode_group 1 = [mode 2]; target_group 1 = [$target, B]; divisions 1 = [3, 1]; };\nA cast $subject choosing { mode_group 1 = [mode 2]; target_group 1 = [B]; divisions 1 = [4]; };",
    );
    let mut session = crate::adapter::fixture_session_for_sources(&[recast.as_bytes()]).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = session(recast.as_bytes(), "unoffered-mode.mtg", path);
        assert_eq!(
            result.code,
            1,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        assert!(
            String::from_utf8_lossy(&result.output)
                .contains("spell did not offer the declared mode choice")
        );
    }
    let unauthorized = DRAGON.0.replace("zone = hand;", "zone = exile;");
    run(
        &actions(&unauthorized, "A cast $subject;"),
        CaseCategory::Illegal,
    );
}

pub(crate) fn sunchaser_requires_attack_only_when_able() {
    let cast = "A cast $subject;\nA attack [] at B;";
    run(&actions(SUNCHASER.0, cast), CaseCategory::Illegal);
    let unable = SUNCHASER.0.replace(
        "zone = hand;",
        "controller = A; zone = battlefield; tapped = true;",
    );
    run(&actions(&unable, "A attack [] at B;"), CaseCategory::Legal);
}
