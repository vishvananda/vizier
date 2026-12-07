//! Full-clause counterexamples for the surveyed land and static-rule packet.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const LANDS: [&str; 5] = [
    include_str!("../../../compliance/cases/sets/SOS/fields-of-strife.mtg"),
    include_str!("../../../compliance/cases/sets/SOS/forum-of-amity.mtg"),
    include_str!("../../../compliance/cases/sets/SOS/paradox-gardens.mtg"),
    include_str!("../../../compliance/cases/sets/SOS/spectacle-summit.mtg"),
    include_str!("../../../compliance/cases/sets/SOS/titan-s-grave.mtg"),
];
const URABRASK: &str = include_str!("testdata/urabrask-the-hidden-legacy.mtg");
const HELM: &str = include_str!("testdata/prowler-s-helm-original.mtg");
const AKOUM: &str =
    include_str!("../../../compliance/cases/sets/ZNR/akoum-warrior-akoum-teeth.mtg");

fn run(source: &str, count: usize, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Fields of Strife",
            "Forum of Amity",
            "Paradox Gardens",
            "Spectacle Summit",
            "Titan's Grave",
            "Gerrard's Battle Cry",
            "Phyrexian Reclamation",
            "Seal of Fire",
            "Seal of Strength",
            "Urabrask the Hidden",
            "Prowler's Helm",
            "Akoum Warrior // Akoum Teeth",
            "Swamp",
            "Forest",
            "Mountain",
            "Plains",
            "Island",
        ])
        .unwrap()
    });
    let mut parsed = parse_input(source, "surveyed-land-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(executed.report.category, expected, "{:?}", executed.report);
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{:?}",
        executed.report
    );
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

#[test]
fn surveyed_lands_enter_tapped_and_surveil_can_keep_or_bin_exactly_one() {
    for source in LANDS {
        facts(
            &run(source, 1, CaseCategory::Legal),
            &["$entered.tapped = true;"],
        );
        facts(
            &run(source, usize::MAX, CaseCategory::Legal),
            &[
                "$surveyor.tapped = true;",
                "$top.zone = A.graveyard;",
                "$bottom.zone = A.library;",
            ],
        );
        let keep = source.replace("choice 0 = $top", "choice 0 = $surveyor");
        facts(
            &run(&keep, usize::MAX, CaseCategory::Legal),
            &[
                "$top.zone = A.library;",
                "$bottom.zone = A.library;",
                "$surveyor.tapped = true;",
            ],
        );
        run(
            &actions(
                source,
                "A play $entered; A activate $entered ability printed 2;",
            ),
            usize::MAX,
            CaseCategory::Illegal,
        );
    }
}

#[test]
fn surveyed_lands_require_both_colors_two_generic_and_an_untapped_source() {
    for (source, first, second) in [
        (LANDS[0], "red", "white"),
        (LANDS[1], "white", "black"),
        (LANDS[2], "green", "blue"),
        (LANDS[3], "blue", "red"),
        (LANDS[4], "black", "green"),
    ] {
        let funded = source.replace(
            "mana A = { colorless: 2 };",
            &format!("mana A = {{ colorless: 2, {first}: 1, {second}: 1 }};"),
        );
        let paid = actions(
            &funded,
            "A activate $surveyor ability printed 3; A choose for $surveyor choice 0 = $top;",
        );
        facts(
            &run(&paid, usize::MAX, CaseCategory::Legal),
            &["$surveyor.tapped = true;"],
        );
        // Tap the other sources in setup so a short or wrong-colored pool
        // cannot be rescued by automatic mana activation.
        let isolated = paid.replace("tapped = false", "tapped = true").replace(
            "as $surveyor { owner = A; controller = A; zone = battlefield; tapped = true; }",
            "as $surveyor { owner = A; controller = A; zone = battlefield; tapped = false; }",
        );
        for short in [
            isolated.replace("colorless: 2", "colorless: 1"),
            isolated.replace(&format!("{first}: 1"), &format!("{first}: 0")),
            isolated.replace(&format!("{second}: 1"), &format!("{second}: 0")),
            isolated.replace("tapped = false", "tapped = true"),
        ] {
            run(&short, 1, CaseCategory::Illegal);
        }
        let repeated = paid
            .replace("colorless: 2", "colorless: 4")
            .replace(&format!("{first}: 1"), &format!("{first}: 2"))
            .replace(&format!("{second}: 1"), &format!("{second}: 2"));
        run(
            &actions(
                &repeated,
                "A activate $surveyor ability printed 3; A choose for $surveyor choice 0 = $top; A activate $surveyor ability printed 3;",
            ),
            usize::MAX,
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn helm_equips_for_two_and_only_its_wearer_requires_wall_blockers() {
    run(HELM, 4, CaseCategory::Legal);
    run(HELM, usize::MAX, CaseCategory::Illegal);
    let wall = HELM.replace("subtypes = [soldier]", "subtypes = [wall]");
    run(&wall, usize::MAX, CaseCategory::Legal);
    let flying = HELM.replace(
        "subtypes = [soldier];",
        "subtypes = [soldier]; abilities { keyword flying; }",
    );
    run(&flying, usize::MAX, CaseCategory::Illegal);
    run(
        &HELM.replace("colorless: 2", "colorless: 1"),
        1,
        CaseCategory::Illegal,
    );
    run(
        &actions(
            HELM,
            "A attack [$wearer] at B hold; B block [$soldier -> $wearer];",
        ),
        usize::MAX,
        CaseCategory::Legal,
    );
}

pub(crate) fn akoum_back_enters_tapped_and_trample_assigns_only_excess_to_player() {
    facts(
        &run(AKOUM, 1, CaseCategory::Legal),
        &["$land.name = \"Akoum Teeth\";", "$land.tapped = true;"],
    );
    run(
        &actions(
            AKOUM,
            "A play $land face back; A activate $land ability printed 2;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let combat = actions(
        AKOUM,
        "A attack [$warrior] at B hold; B block [$blocker -> $warrior]; A assign combat_damage from $warrior = [$blocker: 1, B: 3];",
    );
    facts(
        &run(&combat, usize::MAX, CaseCategory::Legal),
        &["B.life = 17;", "$blocker.zone = B.graveyard;"],
    );
    run(
        &combat.replace("$blocker: 1, B: 3", "$blocker: 0, B: 4"),
        usize::MAX,
        CaseCategory::Illegal,
    );
}

pub(crate) fn urabrask_haste_and_tapped_entry_follow_controller_and_live_source() {
    facts(
        &run(URABRASK, usize::MAX, CaseCategory::Legal),
        &[
            "B.life = 14;",
            "$haste_probe.tapped = true;",
            "$flash_probe.tapped = true;",
            "$flash_artifact.tapped = false;",
        ],
    );
    let missing = URABRASK.replace("  A cast $urabrask;\n", "");
    run(&missing, 2, CaseCategory::Illegal);
    let absent_entry = actions(
        &missing,
        "A pass priority; B cast @flash_probe as $flash_probe;",
    );
    facts(
        &run(&absent_entry, usize::MAX, CaseCategory::Legal),
        &["$flash_probe.tapped = false;"],
    );
    let their_rule = URABRASK.replace(
        "owner = A; controller = A; zone = A.hand;",
        "owner = B; controller = B; zone = battlefield;",
    );
    run(
        &actions(
            &their_rule,
            "A cast @haste_probe as $haste_probe; A activate $haste_probe ability printed 1;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(&their_rule, "A cast @haste_probe as $haste_probe;"),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$haste_probe.tapped = true;"],
    );
}

pub(crate) fn urabrask_departure_ends_haste_and_future_tapped_entry_without_untapping() {
    let source = URABRASK.replace(
        "definitions {",
        r#"definitions {
      card @removal { name = "Generic Creature Removal"; types = [instant];
        abilities { spell destroy_target card_type creature; } }
    "#,
    );
    let removed = "A cast $urabrask; A cast @removal as $removal targeting $urabrask;";
    run(
        &actions(
            &source,
            &format!(
                "{removed} A cast @haste_probe as $haste_probe; A activate $haste_probe ability printed 1;"
            ),
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(
                &source,
                &format!("{removed} A pass priority; B cast @flash_probe as $flash_probe;"),
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &[
            "$urabrask.zone = A.graveyard;",
            "$flash_probe.tapped = false;",
        ],
    );
    facts(
        &run(
            &actions(
                &source,
                "A cast $urabrask; A pass priority; B cast @flash_probe as $flash_probe; A cast @removal as $removal targeting $urabrask;",
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &[
            "$urabrask.zone = A.graveyard;",
            "$flash_probe.tapped = true;",
        ],
    );
}

pub(crate) fn helm_restriction_moves_with_equipment_and_ends_when_equipment_leaves() {
    let source = HELM.replace("colorless: 2", "colorless: 4").replace("definitions {", r#"definitions {
      card @removal { name = "Generic Equipment Removal"; types = [instant];
        abilities { spell destroy_target card_type artifact; } }
    "#).replace("state {", r"state {
      card @wearer as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
    ");
    let moved = "A activate $helm ability printed 2 targeting $wearer; A activate $helm ability printed 2 targeting $other;";
    run(
        &actions(
            &source,
            &format!("{moved} A attack [$wearer] at B hold; B block [$soldier -> $wearer];"),
        ),
        usize::MAX,
        CaseCategory::Legal,
    );
    run(
        &actions(
            &source,
            &format!("{moved} A attack [$other] at B hold; B block [$soldier -> $other];"),
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    facts(
        &run(
            &actions(
                &source,
                "A activate $helm ability printed 2 targeting $wearer; A cast @removal as $removal targeting $helm; A attack [$wearer] at B hold; B block [$soldier -> $wearer];",
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$helm.zone = A.graveyard;"],
    );
}
