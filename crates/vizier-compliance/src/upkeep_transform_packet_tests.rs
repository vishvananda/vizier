//! Recipient impact: these Oracle cards compose existing face, upkeep-history,
//! transform, combat requirement and keyword shapes. No shared representation,
//! visibility, cost, trigger capture or continuation changes are introduced.
//! Owners: `compiler_triggers::upkeep_transform`, `trigger_condition` and the shared
//! transform action; combat owns defender, attack requirements, haste and menace.
//! Positive/negative foundation proof:
//! `foundation.turn.upkeep_transform_zero`, `foundation.turn.upkeep_transform_one`,
//! `foundation.turn.upkeep_transform_two`, `foundation.turn.upkeep_transform_three`,
//! `foundation.turn.upkeep_transform_opponent_two`,
//! `foundation.turn.upkeep_transform_split_one_each`,
//! `foundation.turn.upkeep_transform_back_zero`, `foundation.turn.upkeep_transform_back_one`,
//! `foundation.combat.defender_rejects_attacker`,
//! `foundation.combat.attacks_each_combat_rejects_omission`,
//! `foundation.combat.attacks_each_combat_allows_unable`,
//! `foundation.combat.menace_rejects_single_blocker` and
//! `foundation.combat.menace_allows_two_blockers`.
//! Local recipient comparisons cover initialization, both upkeep resolutions,
//! casting/payment and combat, including refusals. Shared foundation tests cover
//! pending-transform independent roots for both viewers. Admission from the
//! unified integration checkout remains unverified.
use crate::{CaseCategory, CasePackCompiler, ExecutionPath};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CARDS: [(&str, &str, &str); 8] = [
    (
        "ISD",
        "hanweir-watchkeep-bane-of-hanweir",
        "Hanweir Watchkeep // Bane of Hanweir",
    ),
    (
        "ISD",
        "village-ironsmith-ironfang",
        "Village Ironsmith // Ironfang",
    ),
    (
        "SOI",
        "village-messenger-moonrise-intruder",
        "Village Messenger // Moonrise Intruder",
    ),
    (
        "ISD",
        "reckless-waif-merciless-predator",
        "Reckless Waif // Merciless Predator",
    ),
    (
        "SOI",
        "solitary-hunter-one-of-the-pack",
        "Solitary Hunter // One of the Pack",
    ),
    (
        "ISD",
        "tormented-pariah-rampaging-werewolf",
        "Tormented Pariah // Rampaging Werewolf",
    ),
    (
        "SOI",
        "convicted-killer-branded-howler",
        "Convicted Killer // Branded Howler",
    ),
    (
        "ISD",
        "villagers-of-estwald-howlpack-of-estwald",
        "Villagers of Estwald // Howlpack of Estwald",
    ),
];

fn case_path(path: &str) -> std::path::PathBuf {
    std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ))
    .join(path)
}

fn compiler() -> CasePackCompiler {
    let names = CARDS
        .iter()
        .map(|(_, _, name)| *name)
        .chain([
            "Mountain",
            "Island",
            "Plains",
            "Swamp",
            "Forest",
            "Control Magic",
        ])
        .collect::<Vec<_>>();
    CasePackCompiler::for_named_cards(&names).unwrap()
}

fn execute(
    source: &str,
    pack: &vizier_magic::CardPack,
    path: ExecutionPath,
    category: CaseCategory,
) -> String {
    let parsed = crate::parse_input(source, "transform-packet.mtg").unwrap();
    let input = crate::elaborate_input(parsed, pack).unwrap();
    let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
    let result = match crate::execute_fixture_with_path(fixture, &input, path) {
        Ok(result) => result,
        Err(error)
            if category == CaseCategory::Illegal && matches!(path, ExecutionPath::PlayerView) =>
        {
            // Recipient binding may refuse an illegal intent before native execution.
            // Replay the entire preceding prefix to exclude an earlier coverage failure.
            assert_eq!(error.kind(), crate::ComplianceErrorKind::RecipientRejected);
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            let fixture = crate::build_fixture(&prefix, pack.clone()).unwrap();
            let preceding = crate::execute_fixture_with_path(fixture, &prefix, path).unwrap();
            assert_eq!(preceding.report.category, CaseCategory::Legal);
            assert_eq!(preceding.report.outcomes.len(), prefix.actions.len());
            assert!(
                preceding
                    .report
                    .outcomes
                    .iter()
                    .all(|outcome| { outcome.result() == proto::ActionResult::Committed })
            );
            return String::new();
        }
        Err(error) => panic!("{error:?}"),
    };
    assert_eq!(
        result.report.category, category,
        "{source}\n{:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
    assert!(
        result.report.outcomes[..preceding]
            .iter()
            .all(|outcome| { outcome.result() == proto::ActionResult::Committed }),
        "{:?}",
        result.report
    );
    if category == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap()
}

pub(crate) fn assigned_cards_use_per_player_previous_turn_thresholds() {
    const FRONT: &str = "Village Ironsmith";
    const BACK: &str = "Ironfang";
    const SUBJECT: &str = "Village Ironsmith // Ironfang";
    let pack = compiler().compile(&[]).unwrap();
    for suffix in [
        "zero",
        "one",
        "two",
        "three",
        "opponent-two",
        "split-one-each",
        "back-zero",
        "back-one",
    ] {
        let path = case_path(&format!("foundation/07-turn/upkeep-transform-{suffix}.mtg"));
        let source = std::fs::read_to_string(&path).unwrap();
        assert!(source.contains(SUBJECT), "{suffix}: missing {SUBJECT}");
        let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
        let check = vizier_compliance_core::template::expand_check(&check, &source, None)
            .expect("bound upkeep transform checks");
        for (_, _, name) in CARDS {
            let (front, back) = name.split_once(" // ").unwrap();
            let source = source.replace(SUBJECT, name);
            let output = execute(&source, &pack, ExecutionPath::Native, CaseCategory::Legal);
            let check = check.replace(FRONT, front).replace(BACK, back);
            // These checks describe the standalone template's printed subject.
            for assertion in check.lines().filter(|line| {
                !line.is_empty() && !line.contains(".power") && !line.contains(".toughness")
            }) {
                assert!(
                    output.lines().any(|line| line == assertion),
                    "{name}, {suffix}: missing {assertion}\n{output}"
                );
            }
        }
    }
}

pub(crate) fn assigned_transform_sequences_agree_through_player_view() {
    let compiler = compiler();
    for (set, slug, _) in CARDS {
        let path = case_path(&format!("sets/{set}/{slug}.mtg"));
        let source = std::fs::read_to_string(&path).unwrap();
        let parsed = crate::parse_input(&source, "transform-packet.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let native = execute(&source, &pack, ExecutionPath::Native, CaseCategory::Legal);
        let recipient = execute(
            &source,
            &pack,
            ExecutionPath::PlayerView,
            CaseCategory::Legal,
        );
        assert_eq!(native, recipient, "{slug}");
        let check = std::fs::read_to_string(path.with_extension("check")).unwrap();
        for assertion in check.lines().filter(|line| !line.is_empty()) {
            assert!(
                native.lines().any(|line| line == assertion),
                "{slug}: missing {assertion}\n{native}"
            );
        }
    }
}

fn combat_case(name: &str, face: &str, readiness: &str, actions: &str) -> String {
    let (controller, readiness, cast) = if readiness == "new_controller" {
        (
            "B",
            "controlled_since = before_current_turn;",
            "A cast $control targeting $subject;",
        )
    } else {
        ("A", readiness, "")
    };
    format!(
        r#"
compliance = 3;
id = "test.transform_packet_combat";
case = "Oracle face combat restriction";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @blocker {{ name = "Generic Transform Blocker"; types = [creature]; power = 0; toughness = 4; }}
}}
state {{
  turn {{ number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }}
  priority {{ holder = A; started_with = A; passed = []; }}
  card "{name}" as $subject {{ owner = A; controller = {controller}; zone = battlefield; face = {face}; {readiness} }}
  card "Control Magic" as $control {{ owner = A; zone = hand; }}
  mana A = {{ blue: 2, colorless: 2 }};
  card @blocker as $first {{ owner = B; controller = B; zone = battlefield; }}
  card @blocker as $second {{ owner = B; controller = B; zone = battlefield; }}
}}
actions {{ {cast} A pass priority; B pass priority; {actions} }}
"#
    )
}

pub(crate) fn assigned_face_combat_restrictions_reject_only_when_applicable() {
    let compiler = compiler();
    let ready = "controlled_since = before_current_turn;";
    let watchkeep = "Hanweir Watchkeep // Bane of Hanweir";
    let messenger = "Village Messenger // Moonrise Intruder";
    for (name, face, readiness, actions, category) in [
        (
            watchkeep,
            "front",
            ready,
            "A attack [$subject] at B hold;",
            CaseCategory::Illegal,
        ),
        (
            watchkeep,
            "front",
            ready,
            "A attack [] at B hold;",
            CaseCategory::Legal,
        ),
        (
            watchkeep,
            "back",
            ready,
            "A attack [] at B hold;",
            CaseCategory::Illegal,
        ),
        (
            watchkeep,
            "back",
            "controlled_since = before_current_turn; tapped = true;",
            "A attack [] at B hold;",
            CaseCategory::Legal,
        ),
        (
            watchkeep,
            "back",
            "new_controller",
            "A attack [] at B hold;",
            CaseCategory::Legal,
        ),
        (
            messenger,
            "front",
            "new_controller",
            "A attack [$subject] at B hold;",
            CaseCategory::Legal,
        ),
        (
            messenger,
            "back",
            "new_controller",
            "A attack [$subject] at B hold;",
            CaseCategory::Illegal,
        ),
        (
            messenger,
            "back",
            ready,
            "A attack [$subject] at B hold; B block [$first -> $subject];",
            CaseCategory::Illegal,
        ),
        (
            messenger,
            "back",
            ready,
            "A attack [$subject] at B hold; B block [$first -> $subject, $second -> $subject]; A assign combat_damage from $subject = [$first: 2, $second: 0];",
            CaseCategory::Legal,
        ),
        (
            messenger,
            "front",
            ready,
            "A attack [$subject] at B hold; B block [$first -> $subject];",
            CaseCategory::Legal,
        ),
    ] {
        let source = combat_case(name, face, readiness, actions);
        let parsed = crate::parse_input(&source, "transform-combat.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let native = execute(&source, &pack, ExecutionPath::Native, category);
        let recipient = execute(&source, &pack, ExecutionPath::PlayerView, category);
        if category == CaseCategory::Legal {
            assert_eq!(native, recipient);
        }
    }
}
