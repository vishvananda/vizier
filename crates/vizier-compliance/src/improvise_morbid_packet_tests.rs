//! Exact Oracle cards compose existing improvise, death-history, Plot, token,
//! protection and temporary-effect owners. No new representation or view shape.
//! Paired native/recipient checks include issued payments, checkpoint replay,
//! entry/trigger resolution, token roots, combat refusals and cleanup.
//! Canonical IDs: set.AER.fen-hauler, set.AER.maverick-thopterist,
//! set.FDN.guarded-heir, set.DKA.wakedancer, set.OTJ.rictus-robber,
//! set.CSP.white-shield-crusader, set.CSP.stromgald-crusader,
//! set.MIR.wildfire-emissary. Negative proof derives from these same sources.
//! Owners: `compiler_morbid`, `rules_text::morbid_render`, existing mana/combat,
//! Plot and continuous-effect owners. Unified publication admission is unverified.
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
const HAULER: (&str, &str) = case!("AER/fen-hauler");
const THOPTERIST: (&str, &str) = case!("AER/maverick-thopterist");
const HEIR: (&str, &str) = case!("FDN/guarded-heir");
const DANCER: (&str, &str) = case!("DKA/wakedancer");
const ROBBER: (&str, &str) = (
    include_str!("testdata/rictus-robber-morbid-original.mtg"),
    include_str!("testdata/rictus-robber-morbid-original.check"),
);
const WHITE: (&str, &str) = case!("CSP/white-shield-crusader");
const BLACK: (&str, &str) = case!("CSP/stromgald-crusader");
const EMISSARY: (&str, &str) = (
    include_str!("testdata/wildfire-emissary-original.mtg"),
    include_str!("../../../compliance/cases/sets/MIR/wildfire-emissary.check"),
);

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Fen Hauler",
            "Maverick Thopterist",
            "Guarded Heir",
            "Wakedancer",
            "Rictus Robber",
            "White Shield Crusader",
            "Stromgald Crusader",
            "Wildfire Emissary",
            "Fault Line",
            "Deathlace",
            "Purelace",
            "Forest",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "improvise-morbid-packet.mtg").unwrap();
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
            // A legality refusal is accepted only after its entire setup
            // succeeds. Coverage, export, vocabulary and budget errors fail.
            let mut prefix = input.clone();
            prefix.actions.pop().unwrap();
            if prefix.actions.is_empty() {
                prefix.actions = parse_input(&actions(source, "A pass priority;"), "root.mtg")
                    .unwrap()
                    .actions;
            }
            let mut prefixes = Vec::new();
            for prefix_path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
                let done = execute_fixture_with_path(
                    build_fixture(&prefix, pack.clone()).unwrap(),
                    &prefix,
                    prefix_path,
                )
                .unwrap();
                assert_eq!(done.report.category, CaseCategory::Legal);
                assert_eq!(done.report.outcomes.len(), prefix.actions.len());
                assert!(done.report.replay_checked);
                prefixes.push(serialize_observation(&observe(&done, &prefix).unwrap()).unwrap());
            }
            assert_eq!(prefixes[0], prefixes[1]);
            continue;
        }
        let done = result.unwrap_or_else(|error| panic!("{path:?}: {error}\n{source}"));
        assert_eq!(
            done.report.category, expected,
            "{path:?}: {:?}\n{source}",
            done.report
        );
        assert_eq!(done.report.outcomes.len(), input.actions.len());
        let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            done.report.outcomes[..preceding].iter().all(|outcome| {
                matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                )
            }),
            "{path:?}: {:?}",
            done.report
        );
        if expected == CaseCategory::Illegal {
            assert_eq!(
                done.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        } else {
            assert!(done.report.replay_checked);
        }
        outputs.push(serialize_observation(&observe(&done, &input).unwrap()).unwrap());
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
fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| matches_fact(line, fact)),
            "missing {fact}: {output}"
        );
    }
}
fn matches_fact(actual: &str, expected: &str) -> bool {
    if actual == expected {
        return true;
    }
    let unordered = |line: &str| {
        let (field, value) = line.split_once(" = [")?;
        if field != "battlefield.objects"
            && ![".colors", ".card_types", ".subtypes", ".supertypes"]
                .iter()
                .any(|suffix| field.ends_with(suffix))
        {
            return None;
        }
        let body = value.strip_suffix("];")?;
        let mut items = body.split(", ").map(str::to_owned).collect::<Vec<_>>();
        items.sort();
        Some((field.to_owned(), items))
    };
    matches!((unordered(actual), unordered(expected)), (Some(a), Some(b)) if a == b)
}
fn extra_state(source: &str, extra: &str) -> String {
    source.replace("\n}\n\nactions {", &format!("\n{extra}\n}}\n\nactions {{"))
}
fn definition(source: &str, extra: &str) -> String {
    if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{\n{extra}"), 1)
    } else {
        source.replacen(
            "state {",
            &format!("definitions {{\n{extra}\n}}\n\nstate {{"),
            1,
        )
    }
}

pub(crate) fn recipient_card_contracts() {
    morbid_and_plot_conditions_survive_replay();
}

#[test]
fn canonical_cards_and_payment_refusals() {
    for (source, check) in [
        HAULER, THOPTERIST, HEIR, DANCER, ROBBER, WHITE, BLACK, EMISSARY,
    ] {
        let output = run(source, CaseCategory::Legal);
        for fact in check
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            facts(&output, &[fact]);
        }
    }
    for (source, body, before, after) in [
        (HAULER.0, "A cast $paid;", "black: 1", "black: 0"),
        (THOPTERIST.0, "A cast $thopterist;", "red: 1", "red: 0"),
        (THOPTERIST.0, "A cast $thopterist;", "blue: 1", "blue: 0"),
    ] {
        run(
            &actions(&source.replace(before, after), body),
            CaseCategory::Illegal,
        );
    }
    for (source, body) in [
        (HAULER.0, "A cast $paid;"),
        (THOPTERIST.0, "A cast $thopterist;"),
    ] {
        for restriction in [
            "owner = A; controller = A; zone = battlefield; tapped = true;",
            "owner = B; controller = B; zone = battlefield;",
        ] {
            let limited = source.replace(
                "as $artifact2 { owner = A; controller = A; zone = battlefield; }",
                &format!("as $artifact2 {{ {restriction} }}"),
            );
            assert_ne!(limited, source);
            run(&actions(&limited, body), CaseCategory::Illegal);
        }
    }
}

pub(crate) fn artifact_evasion_and_protection_are_exact() {
    run(
        &actions(
            HAULER.0,
            "A cast $paid; A attack [$attacker] at B hold; B block [$blocker -> $attacker];",
        ),
        CaseCategory::Illegal,
    );
    // Both Crusaders' protection must forbid matching flying blockers even
    // without activating flying. A nonmatching blocker remains legal.
    for (source, protected) in [
        (WHITE.0, "black"),
        (BLACK.0, "white"),
        (EMISSARY.0, "white"),
    ] {
        let alias = if source == EMISSARY.0 {
            "$emissary"
        } else {
            "$crusader"
        };
        for color in [protected, "green"] {
            let source = definition(
                source,
                &format!(
                    "card @blocker {{ name = \"Generic Colored Flyer\"; colors = [{color}]; types = [creature]; power = 0; toughness = 8; abilities {{ keyword flying; }} }}"
                ),
            );
            let source = extra_state(
                &source,
                "  card @blocker as $blocker { owner = B; controller = B; zone = battlefield; }",
            );
            run(
                &actions(
                    &source,
                    &format!("A attack [{alias}] at B hold; B block [$blocker -> {alias}];"),
                ),
                if color == protected {
                    CaseCategory::Illegal
                } else {
                    CaseCategory::Legal
                },
            );
        }
    }
    for source in [WHITE.0, BLACK.0] {
        let source = definition(
            source,
            "card @blocker { name = \"Generic Ground Blocker\"; colors = [green]; types = [creature]; power = 0; toughness = 8; }",
        );
        let source = extra_state(
            &source,
            "  card @blocker as $blocker { owner = B; controller = B; zone = battlefield; }",
        );
        run(
            &actions(
                &source,
                "A activate $crusader ability printed 2; A attack [$crusader] at B hold; B block [$blocker -> $crusader];",
            ),
            CaseCategory::Illegal,
        );
        run(
            &actions(
                &source,
                "A attack [$crusader] at B hold; B block [$blocker -> $crusader];",
            ),
            CaseCategory::Legal,
        );
    }
}

fn morbid_and_plot_conditions_survive_replay() {
    for (source, no_death, objects) in [
        (
            DANCER.0,
            "A cast $before; A cast $wakedancer;",
            "battlefield.objects = [$victim, $before, $wakedancer];",
        ),
        (
            ROBBER.0,
            "A cast @return as $return targeting $before;",
            "battlefield.objects = [$victim, $before];",
        ),
    ] {
        facts(
            &run(&actions(source, no_death), CaseCategory::Legal),
            &[objects, "stack.objects = [];"],
        );
    }
    let source = actions(
        ROBBER.0,
        "A activate $robber ability printed 2; checkpoint; A cast $robber;",
    );
    run(&source, CaseCategory::Illegal);
    let ordinary_exile = ROBBER.0.replace("zone = hand;", "zone = exile;");
    run(
        &actions(&ordinary_exile, "A cast $robber;"),
        CaseCategory::Illegal,
    );
    let short = ROBBER.0.replace("colorless: 2", "colorless: 1");
    run(
        &actions(&short, "A activate $robber ability printed 2;"),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            ROBBER.0,
            "A pass priority; B pass priority; A activate $robber ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    let prefix = actions(
        ROBBER.0,
        "A activate $robber ability printed 2; checkpoint;",
    );
    facts(
        &run(&prefix, CaseCategory::Legal),
        &["$robber.zone = exile;", "stack.objects = [];"],
    );
}

pub(crate) fn pumps_stack_only_on_source_and_expire() {
    for (source, alias, stat, ability) in [
        (WHITE.0, "$crusader", "3", "3"),
        (BLACK.0, "$crusader", "3", "3"),
        (EMISSARY.0, "$emissary", "3", "2"),
    ] {
        let name = if source == WHITE.0 {
            "White Shield Crusader"
        } else if source == BLACK.0 {
            "Stromgald Crusader"
        } else {
            "Wildfire Emissary"
        };
        let source = extra_state(
            source,
            &format!(
                "  card \"{name}\" as $other {{ owner = A; controller = A; zone = battlefield; }}"
            ),
        );
        let body = format!(
            "A activate {alias} ability printed {ability}; checkpoint; A activate {alias} ability printed {ability};"
        );
        facts(
            &run(&actions(&source, &body), CaseCategory::Legal),
            &[&format!("{alias}.power = 4;"), "$other.power = 2;"],
        );
        let color = if name == "White Shield Crusader" {
            "white"
        } else if name == "Stromgald Crusader" {
            "black"
        } else {
            "red"
        };
        let short = source
            .replace(&format!("{color}: 5"), &format!("{color}: 3"))
            .replace("red: 2, colorless: 2", "red: 1, colorless: 1");
        facts(
            &run(&actions(&short, &body), CaseCategory::Illegal),
            &[&format!("{alias}.power = {stat};")],
        );
        let cleanup = format!("{body} A attack [] at B; B attack [] at A;");
        facts(
            &run(&actions(&source, &cleanup), CaseCategory::Legal),
            &[&format!("{alias}.power = 2;"), "$other.power = 2;"],
        );
    }
    // Flying also expires: after cleanup a green flying attacker cannot be
    // blocked by either Crusader; a ground attacker can be blocked.
    for source in [WHITE.0, BLACK.0] {
        for flying in [false, true] {
            let keywords = if flying {
                "abilities { keyword flying; }"
            } else {
                ""
            };
            let source = definition(
                source,
                &format!(
                    "card @attacker {{ name = \"Generic Green Attacker\"; colors = [green]; types = [creature]; power = 0; toughness = 8; {keywords} }}"
                ),
            );
            let source = extra_state(
                &source,
                "  card @attacker as $attacker { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }",
            );
            let body = "A activate $crusader ability printed 2; checkpoint; A attack [] at B; B attack [$attacker] at A hold; A block [$crusader -> $attacker];";
            run(
                &actions(&source, body),
                if flying {
                    CaseCategory::Illegal
                } else {
                    CaseCategory::Legal
                },
            );
        }
    }
}
