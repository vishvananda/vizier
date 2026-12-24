//! These cards compose existing dash, backup, modular, combat and pump owners.
//! The canonical positive cases and negative probes below exercise both views,
//! issued payments, choices, departure, resolution and independent roots.
//! The audit witness belongs to `semantic_audit_successors` and the canonical
//! `semantic_reference_export`; the class case is
//! `foundation.effects.modular_identical_sources_root_audit`. Negative combat
//! probes are `warbrute_requires_attack_only_when_able` and
//! `imp_flying_and_cannot_block_are_independent`.
//! This is local evidence; unified integration `PlayerView` admission is unverified.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceError, ComplianceErrorKind, ExecutedFixture,
    ExecutionPath, build_fixture, elaborate_input, execute_fixture_with_path, observe, parse_input,
    serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];
const WARBRUTE: &str = include_str!("../../../compliance/cases/sets/DTK/sprinting-warbrute.mtg");
const IMP: &str = include_str!("../../../compliance/cases/sets/DTK/reckless-imp.mtg");
const STINGER: &str = include_str!("../../../compliance/cases/sets/DST/arcbound-stinger.mtg");
const CHAMPION: &str =
    include_str!("../../../compliance/cases/sets/MOC/death-greeter-s-champion.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Pitiless Horde",
            "Sprinting Warbrute",
            "Death-Greeter's Champion",
            "Riders of Rohan",
            "Lightning Berserker",
            "Reckless Imp",
            "Arcbound Lancer",
            "Arcbound Stinger",
            "Sliver Construct",
            "Murder",
            "Mountain",
            "Swamp",
            "Plains",
            "Forest",
            "Island",
        ])
        .unwrap()
    })
}

fn with_actions(source: &str, actions: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {actions} }}")
}

fn execute(source: &str, path: ExecutionPath) -> Result<ExecutedFixture, ComplianceError> {
    let source = match path {
        ExecutionPath::Native => source.replace("\"boundary:recipient-root-order\", ", ""),
        ExecutionPath::PlayerView => {
            source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        }
    };
    let parsed = parse_input(&source, "dash-modular-probe.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path)?;
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{path:?}: {:?}",
        result.report
    );
    Ok(result)
}

fn legal(source: &str, path: ExecutionPath) -> ExecutedFixture {
    let result = execute(source, path).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{path:?}: {:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    result
}

fn rejected(source: &str, prefix: &str, final_action: &str, path: ExecutionPath) {
    // An admission refusal must not conceal an unsuccessful setup or payment.
    if !prefix.trim().is_empty() {
        legal(&with_actions(source, prefix), path);
    }
    match execute(
        &with_actions(source, &format!("{prefix} {final_action}")),
        path,
    ) {
        Ok(result) => {
            assert_eq!(
                result.report.category,
                CaseCategory::Illegal,
                "{path:?}: {:?}",
                result.report
            );
            let outcomes = &result.report.outcomes;
            assert!(
                outcomes[..outcomes.len() - 1]
                    .iter()
                    .all(|outcome| matches!(
                        outcome.result(),
                        ActionResult::Committed | ActionResult::Suspended | ActionResult::Cancelled
                    ))
            );
            assert_eq!(outcomes.last().unwrap().result(), ActionResult::Rejected);
        }
        Err(error) => {
            assert!(
                matches!(path, ExecutionPath::PlayerView),
                "{path:?}: {error}"
            );
            assert_eq!(
                error.kind(),
                ComplianceErrorKind::RecipientRejected,
                "{error}"
            );
        }
    }
}

fn canonical(source: &str, expected: &str) {
    for path in PATHS {
        let result = legal(source, path);
        let parsed = parse_input(source, "dash-modular-case.mtg").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: missing {fact}\n{output}"
            );
        }
    }
}

macro_rules! card_case {
    ($name:ident, $path:literal) => {
        pub(crate) fn $name() {
            canonical(
                include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
                include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
            );
        }
    };
}
card_case!(pitiless_horde, "DTK/pitiless-horde");
card_case!(sprinting_warbrute, "DTK/sprinting-warbrute");
card_case!(lightning_berserker, "DTK/lightning-berserker");
card_case!(reckless_imp, "DTK/reckless-imp");
card_case!(riders_of_rohan, "LTC/riders-of-rohan");
card_case!(death_greeters_champion, "MOC/death-greeter-s-champion");
card_case!(arcbound_lancer, "DST/arcbound-lancer");
card_case!(arcbound_stinger, "DST/arcbound-stinger");

pub(crate) fn warbrute_requires_attack_only_when_able() {
    for path in PATHS {
        rejected(
            WARBRUTE,
            "A cast $warbrute choosing { mode_group 1 = [mode 2]; };",
            "A attack [] at B hold;",
            path,
        );
        legal(
            &with_actions(
                WARBRUTE,
                "A cast $ordinary choosing { mode_group 1 = [mode 1]; }; A attack [] at B hold;",
            ),
            path,
        );
        let tapped = WARBRUTE.replace("as $warbrute { owner = A; zone = hand; }", "as $warbrute { owner = A; controller = A; zone = battlefield; tapped = true; controlled_since = before_current_turn; }");
        legal(&with_actions(&tapped, "A attack [] at B hold;"), path);
    }
}

pub(crate) fn imp_flying_and_cannot_block_are_independent() {
    for path in PATHS {
        rejected(
            IMP,
            "A cast $imp choosing { mode_group 1 = [mode 2]; }; A attack [$imp] at B hold;",
            "B block [$ground -> $imp];",
            path,
        );
        let defending = IMP.replace("active = A", "active = B").replace("upcoming = [B, A]", "upcoming = [A, B]")
            .replace("as $ordinary { owner = A; zone = hand; }", "as $ordinary { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
        rejected(
            &defending,
            "B attack [$attacker] at A hold;",
            "A block [$ordinary -> $attacker];",
            path,
        );
    }
}

fn has_keyword(result: &ExecutedFixture, alias: &str, keyword: &str) -> bool {
    let engine = &result.fixture.engine;
    let aliases = crate::observe::live_aliases(engine, &result.lineages);
    let keyword = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for(keyword)
        .unwrap();
    engine
        .current_characteristics(aliases[alias])
        .unwrap()
        .keywords
        .contains(&keyword)
}

pub(crate) fn backup_double_strike_expires_but_printed_double_strike_remains() {
    let prefix = CHAMPION.split_once("  A attack").unwrap().0.to_owned() + "}";
    for path in PATHS {
        let granted = legal(&prefix, path);
        assert!(has_keyword(&granted, "recipient", "Double strike"));
        let expired = legal(CHAMPION, path);
        assert!(!has_keyword(&expired, "recipient", "Double strike"));
        assert!(has_keyword(&expired, "ordinary", "Double strike"));
    }
}

pub(crate) fn modular_entry_and_flying_precede_death() {
    for path in PATHS {
        let entry = legal(&with_actions(STINGER, "A cast $entry;"), path);
        let aliases = crate::observe::live_aliases(&entry.fixture.engine, &entry.lineages);
        let characteristics = entry
            .fixture
            .engine
            .current_characteristics(aliases["entry"])
            .unwrap();
        assert_eq!(
            characteristics.power.map(vizier_core::CheckedI64::get),
            Some(1)
        );
        assert_eq!(
            characteristics.toughness.map(vizier_core::CheckedI64::get),
            Some(1)
        );
        rejected(
            STINGER,
            "A attack [$source] at B hold;",
            "B block [$target -> $source];",
            path,
        );
    }
}

pub(crate) fn identical_modular_sources_keep_distinct_successors_in_root_audit() {
    canonical(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/modular-identical-sources-root-audit.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/modular-identical-sources-root-audit.check"
        ),
    );
}

macro_rules! dash_underpayment {
    ($test:ident, $path:literal, $old:literal, $mana:literal, $alias:literal) => {
        pub(crate) fn $test() {
            let case = include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"));
            assert!(case.contains($old), "{}: {}", $path, $old);
            let source = case
                .replace($old, $mana)
                .replace("active = B;", "active = A;")
                .replace(
                    "holder = B; started_with = B;",
                    "holder = A; started_with = A;",
                )
                .replace("phase = postcombat_main;", "phase = precombat_main;");
            for path in PATHS {
                rejected(
                    &source,
                    "",
                    concat!(
                        "A cast $",
                        $alias,
                        " choosing { mode_group 1 = [mode 2]; };"
                    ),
                    path,
                );
            }
        }
    };
}

dash_underpayment!(
    pitiless_dash_requires_two_black,
    "DTK/pitiless-horde",
    "card \"Swamp\" as $a_swamp_2",
    // The empty declared pool keeps default completion from adding a source.
    "mana A = { red: 0 };\n  card \"Wastes\" as $a_swamp_2",
    "dashed"
);
dash_underpayment!(
    warbrute_dash_requires_four_mana,
    "DTK/sprinting-warbrute",
    "colorless: 7, red: 2",
    "colorless: 2, red: 1",
    "warbrute"
);
dash_underpayment!(
    champion_dash_requires_four_mana,
    "MOC/death-greeter-s-champion",
    "colorless: 5, red: 2",
    "colorless: 2, red: 1",
    "champion"
);
dash_underpayment!(
    riders_dash_requires_six_mana,
    "LTC/riders-of-rohan",
    "colorless: 7, red: 2, white: 2",
    "colorless: 3, red: 1, white: 1",
    "riders"
);
dash_underpayment!(
    lightning_dash_requires_red,
    "DTK/lightning-berserker",
    "red: 5",
    "black: 1",
    "dashed"
);
dash_underpayment!(
    imp_dash_requires_two_mana,
    "DTK/reckless-imp",
    "colorless: 3, black: 2",
    "black: 1",
    "imp"
);

pub(crate) fn lightning_pump_requires_red_and_each_activation_pays() {
    let source = include_str!("../../../compliance/cases/sets/DTK/lightning-berserker.mtg");
    for path in PATHS {
        rejected(
            &source.replace("red: 5", "black: 5"),
            "",
            "A activate $berserker ability printed 1;",
            path,
        );
        rejected(
            &source.replace("red: 5", "red: 2"),
            "A activate $berserker ability printed 1; A activate $berserker ability printed 1;",
            "A activate $berserker ability printed 1;",
            path,
        );
    }
}
