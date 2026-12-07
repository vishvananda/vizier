//! Recipient impact: existing captured upkeep triggers, defined tokens,
//! graveyard self-exile costs, combat restrictions and ascend conditions.
//! Owners: `compiler_triggers::upkeep_create_token`, `token_creation`, costs,
//! `triggers_step` and continuous modifiers. The three assigned set cases and
//! their mutations below cover initial state, payment, pending triggers,
//! resolution and source departure. No representation or mapping changes.
//! Unified integration admission remains unverified; these are local proofs.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutionPath, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const FORCE: &str = include_str!("../../../compliance/cases/sets/TMP/verdant-force.mtg");
const DRYAD: &str = include_str!("../../../compliance/cases/sets/RIX/tendershoot-dryad.mtg");
const LACKEY: &str = include_str!("../../../compliance/cases/sets/SNC/expendable-lackey.mtg");
const ACTIVATE: &str =
    "A activate $lackey ability printed 1 creating $fish choosing { exile = $lackey; };";

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool, facts: &[&str]) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Verdant Force",
            "Tendershoot Dryad",
            "Expendable Lackey",
            "Forest",
            "Mountain",
            "Plains",
            "Island",
            "Swamp",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "upkeep-token-review").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut native = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let execution =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        let result = match execution {
            Ok(result) => result,
            Err(error) if !legal && path == ExecutionPath::PlayerView => {
                assert_eq!(
                    error.kind(),
                    ComplianceErrorKind::RecipientRejected,
                    "{source}: {error}"
                );
                let mut prefix = input.clone();
                prefix.actions.pop();
                if !prefix.actions.is_empty() {
                    let setup = execute_fixture_with_path(
                        build_fixture(&prefix, pack.clone()).unwrap(),
                        &prefix,
                        path,
                    )
                    .unwrap();
                    assert_eq!(setup.report.category, CaseCategory::Legal);
                    assert_eq!(setup.report.outcomes.len(), prefix.actions.len());
                }
                continue;
            }
            Err(error) => panic!("{source}: {error}"),
        };
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{source}\n{:?}",
            result.report
        );
        let prefix = input.actions.len() - usize::from(!legal);
        assert!(
            result.report.outcomes[..prefix]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "setup failed: {source}\n{:?}",
            result.report
        );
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
        if legal {
            assert!(result.report.replay_checked);
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            for fact in facts {
                assert!(
                    output.lines().any(|line| line == *fact),
                    "missing {fact}: {output}"
                );
            }
            if let Some(expected) = &native {
                assert_eq!(&output, expected);
            } else {
                native = Some(output);
            }
        }
    }
}

pub(crate) fn each_upkeep_uses_each_sources_controller_and_survives_departure() {
    for source in [FORCE, DRYAD] {
        run(
            source,
            true,
            &["$created_token_1.controller = A;", "stack.objects = [];"],
        );
        let own_upkeep = source
            .replace("active = A; phase = ending", "active = B; phase = ending")
            .replace("upcoming = [B, A]", "upcoming = [A, B]")
            .replace(
                "holder = A; started_with = A;",
                "holder = B; started_with = B;",
            );
        run(
            &actions(
                &own_upkeep,
                "B pass priority; A pass priority; A pass priority; B pass priority;",
            ),
            true,
            &["$created_token_1.controller = A;", "stack.objects = [];"],
        );
    }
    let two = FORCE.replace("state {", "state { card \"Verdant Force\" as $second { owner = B; controller = B; zone = battlefield; }");
    run(
        &actions(
            &two,
            "A pass priority; B pass priority; B pass priority; A pass priority; B pass priority; A pass priority;",
        ),
        true,
        &[
            "$created_token_1.controller = B;",
            "$created_token_2.controller = A;",
            "stack.objects = [];",
        ],
    );
    let removal = FORCE.replace("state {", "definitions { card @remove { name = \"Generic Removal\"; types = [instant]; oracle_text = \"Destroy target creature.\"; } } state {");
    run(
        &actions(
            &removal,
            "A pass priority; B pass priority; B cast @remove targeting $subject; B pass priority; A pass priority;",
        ),
        true,
        &[
            "$subject.zone = A.graveyard;",
            "$created_token_1.controller = A;",
            "$created_token_1.power = 1;",
            "stack.objects = [];",
        ],
    );
}

#[test]
fn blessing_threshold_persistence_and_buff_source_are_distinct() {
    run(
        DRYAD,
        true,
        &[
            "$own.power = 3;",
            "$opposing.power = 1;",
            "$other.power = 2;",
            "$subject.power = 2;",
        ],
    );
    let nine = DRYAD.replace(
        "  card \"Forest\" as $land_6 { owner = A; controller = A; zone = battlefield; }",
        "",
    );
    run(
        &nine,
        true,
        &["$own.power = 1;", "$created_token_1.power = 1;"],
    );
    let removal = DRYAD.replace(
        "state {",
        concat!(
            "state {\n",
            "  card \"Strip Mine\" as $mine { owner = B; controller = B; zone = battlefield; }\n",
            "  card \"Seal of Doom\" as $seal { owner = B; controller = B; zone = battlefield; }",
        ),
    );
    let body = DRYAD
        .split_once("actions {")
        .unwrap()
        .1
        .trim_end()
        .strip_suffix('}')
        .unwrap();
    run(
        &actions(
            &removal,
            &format!("{body} B activate $mine ability printed 2 targeting $land_1;"),
        ),
        true,
        &[
            "$land_1.zone = A.graveyard;",
            "$own.power = 3;",
            "$created_token_1.power = 3;",
        ],
    );
    run(
        &actions(
            &removal,
            &format!("{body} B activate $seal ability printed 1 targeting $subject;"),
        ),
        true,
        &[
            "$subject.zone = A.graveyard;",
            "$own.power = 1;",
            "$created_token_1.power = 1;",
        ],
    );
}

pub(crate) fn lackey_enforces_self_exile_payment_zone_and_sorcery_timing() {
    run(
        LACKEY,
        true,
        &[
            "$lackey.zone = exile;",
            "$fish.power = 1;",
            "$fish.colors = [blue];",
        ],
    );
    for source in [
        LACKEY.replace("blue: 1", "blue: 0"),
        LACKEY.replace("colorless: 1, ", ""),
        LACKEY.replace("zone = graveyard;", "zone = battlefield;"),
        LACKEY.replace("zone = graveyard;", "zone = hand;"),
        LACKEY.replace("state {", "state { turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = A; started_with = B; passed = [B]; }"),
        LACKEY.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }"),
    ] { run(&actions(&source, ACTIVATE), false, &[]); }
    let stack = LACKEY.replace("state {", "definitions { card @probe { name = \"Generic Probe\"; types = [instant]; oracle_text = \"You gain 1 life.\"; } } state {");
    run(
        &actions(&stack, &format!("A cast @probe hold; {ACTIVATE}")),
        false,
        &[],
    );
    let repeat = LACKEY.replace("colorless: 1, blue: 1", "colorless: 2, blue: 2");
    run(
        &actions(
            &repeat,
            &format!("{ACTIVATE} A pass priority; B pass priority; {ACTIVATE}"),
        ),
        false,
        &[],
    );
}

pub(crate) fn created_fish_rejects_an_otherwise_legal_blocker() {
    let source = LACKEY.replace("state {", "definitions { card @blocker { name = \"Generic Blocker\"; types = [creature]; power = 2; toughness = 2; } } state { card @blocker as $blocker { owner = B; controller = B; zone = battlefield; } card \"Forest\" as $a_draw { owner = A; zone = library; } card \"Forest\" as $b_draw { owner = B; zone = library; }");
    let body = format!(
        "{ACTIVATE} A pass priority; B pass priority; A attack [] at B; A pass priority; B pass priority; A pass priority; B pass priority; B pass priority; A pass priority; B pass priority; A pass priority; B attack [] at A; B pass priority; A pass priority; B pass priority; A pass priority; A pass priority; B pass priority; A pass priority; B pass priority; A attack [$fish] at B hold;"
    );
    run(
        &actions(&source, &body),
        true,
        &["$fish.tapped = true;", "$blocker.tapped = false;"],
    );
    run(
        &actions(&source, &format!("{body} B block [$blocker -> $fish];")),
        false,
        &[],
    );
}
