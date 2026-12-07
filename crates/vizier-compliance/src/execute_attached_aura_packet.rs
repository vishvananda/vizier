use crate::{
    CaseCategory, ExecutedFixture, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_magic::state::MagicEventKind;
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case {
    ($path:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/",
            $path,
            ".mtg"
        ))
    };
}
const SHUFFLE: &str = case!("05-effects/attached-creature-owner-library-shuffle");
const REATTACH: &str = case!("05-effects/aura-source-reattaches-to-other-creature");
// This review mutates local Aura definitions to test shared granted abilities.
const LIFE: &str = include_str!("testdata/attached-creature-granted-life-activation-original.mtg");
const MANA: &str = include_str!("testdata/attached-mana-grant-review.mtg");
const UNTAP: &str = case!("05-effects/attached-creature-tap-and-untap-restriction");

fn run(source: &str, rejected: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<crate::CasePackCompiler> = std::sync::OnceLock::new();
    let parsed = parse_input(source, "attached-aura-packet.mtg").unwrap();
    let compiler = COMPILER.get_or_init(|| {
        crate::CasePackCompiler::for_named_cards(&[
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Dramatic Accusation",
            "Balduvian Bears",
            "Kjeldoran Pride",
            "Demystify",
        ])
        .unwrap()
    });
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}\n{source}",
        executed.report
    );
    assert_eq!(
        executed.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}\n{source}",
        executed.report
    );
    assert!(
        executed.report.outcomes[..input.actions.len() - 1]
            .iter()
            .all(|outcome| outcome.result() == proto::ActionResult::Committed)
    );
    assert_eq!(
        executed.report.outcomes.last().unwrap().result(),
        if rejected {
            proto::ActionResult::Rejected
        } else {
            proto::ActionResult::Committed
        }
    );
    if !rejected {
        assert!(executed.report.replay_checked);
    }
    executed
}

fn shuffles(executed: &ExecutedFixture) -> usize {
    executed
        .fixture
        .engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
        .count()
}

fn stats(executed: &ExecutedFixture, alias: &str) -> (i64, i64) {
    let current = executed
        .fixture
        .engine
        .current_characteristics(executed.fixture.objects[alias])
        .unwrap();
    (
        current.power.unwrap().get(),
        current.toughness.unwrap().get(),
    )
}

fn destroy_definition(types: &str) -> String {
    format!(
        r#"  card @destroy {{ name = "Generic Response"; mana_cost = [colored white 1]; colors = [white]; types = [instant]; abilities {{ spell destroy_target card_types [{types}]; }} }}
"#
    )
}

fn respond(source: &str, activation: &str, target: &str, types: &str) -> String {
    let (source, destroy) = if source.contains("compliance = 5;") {
        assert_eq!(types, "enchantment");
        (
            source.to_owned(),
            "oracle \"fd591199-9f7a-4147-a150-13279dbb4498\"",
        )
    } else {
        let definition = destroy_definition(types);
        let source = if source.contains("definitions {\n") {
            source.replace("definitions {\n", &format!("definitions {{\n{definition}"))
        } else {
            source.replace(
                "state {\n",
                &format!("definitions {{\n{definition}}}\n\nstate {{\n"),
            )
        };
        (source, "@destroy")
    };
    source.replace("state {\n", "state {\n  mana B = { white: 1 };\n")
        .replace(activation, &format!("{} hold;\n  A pass priority;\n  B cast {destroy} as $destroy targeting {target} hold;\n  B pass priority;\n  A pass priority;\n  A pass priority;\n  B pass priority;", activation.trim_end_matches(';')))
}

pub(super) fn owner_shuffle_and_attachment_incarnations() {
    let activation = "A activate $aura ability printed 4;";
    let cast_only = SHUFFLE.replace(activation, "checkpoint;");
    let result = run(&cast_only, false);
    assert!(tapped(&result, "target"));
    assert_eq!(shuffles(&result), 0);
    assert_eq!(shuffles(&run(SHUFFLE, false)), 1);
    // The Aura's last known attachment identifies the still-live creature.
    assert_eq!(
        shuffles(&run(
            &respond(SHUFFLE, activation, "$aura", "enchantment"),
            false
        )),
        1
    );
    // A departed creature ends the attachment; neither an error nor a shuffle follows.
    assert_eq!(
        shuffles(&run(
            &respond(SHUFFLE, activation, "$target", "creature"),
            false
        )),
        0
    );
    let repeated = SHUFFLE.replace("blue: 3", "blue: 5").replace(activation,
        "A activate $aura ability printed 4 hold;\n  A activate $aura ability printed 4;\n  A pass priority;\n  B pass priority;");
    assert_eq!(shuffles(&run(&repeated, false)), 1);
    let result = run(UNTAP, false);
    for (alias, expected) in [("target", true), ("other", false)] {
        assert_eq!(tapped(&result, alias), expected);
    }
}

pub(super) fn aura_retargeting_and_repeated_activations() {
    let result = run(REATTACH, false);
    assert_eq!(stats(&result, "old"), (2, 2));
    assert_eq!(stats(&result, "new"), (3, 4));
    let repeated = REATTACH.replace("blue: 3, colorless: 1", "blue: 2, colorless: 5")
        .replace("  A activate $aura ability printed 3 targeting $new;", "  A activate $aura ability printed 3 targeting $new;\n  A activate $aura ability printed 3 targeting $old;");
    let result = run(&repeated, false);
    assert_eq!(stats(&result, "old"), (3, 4));
    assert_eq!(stats(&result, "new"), (2, 2));
    run(
        &REATTACH.replace("printed 3 targeting $new", "printed 3 targeting $old"),
        true,
    );
    // Two pending reattachments to one host: the first resolves, making the second target illegal.
    let pending = repeated
        .replace(
            "targeting $new;\n  A activate",
            "targeting $new hold;\n  A activate",
        )
        .replace(
            "A activate $aura ability printed 3 targeting $old;",
            "A activate $aura ability printed 3 targeting $new;",
        );
    let result = run(&pending, false);
    assert_eq!(stats(&result, "old"), (2, 2));
    assert_eq!(stats(&result, "new"), (3, 4));
    let departing = respond(
        REATTACH,
        "A activate $aura ability printed 3 targeting $new;",
        "$aura",
        "enchantment",
    );
    let result = run(&departing, false);
    assert_eq!(stats(&result, "old"), (2, 2));
    assert_eq!(stats(&result, "new"), (2, 2));
}

pub(super) fn creature_grants_pay_and_use_the_recipient_controller() {
    run(LIFE, false);
    let copies = LIFE
        .replace("mana A = { white: 1 }", "mana A = { white: 2 }")
        .replace(
            "state {\n",
            "state {\n  card @aura as $second { owner = A; controller = A; zone = hand; }\n",
        )
        .replace(
            "  A pass priority;",
            "  A cast $second targeting $target;\n  A pass priority;",
        )
        .replace("B activate $target ability printed 1;", "checkpoint;");
    let result = run(&copies, false);
    let current = result
        .fixture
        .engine
        .current_characteristics(result.fixture.objects["target"])
        .unwrap();
    assert_eq!(
        current.abilities.len(),
        1,
        "identical grants share a canonical characteristic ability ID"
    );
    // Removing one of two grant sources must leave the other source's ability usable.
    let one_left = copies
        .replace(
            "definitions {\n",
            &format!("definitions {{\n{}", destroy_definition("enchantment")),
        )
        .replace("white: 1, colorless: 1", "white: 2, colorless: 1")
        .replace(
            "checkpoint;",
            "B cast @destroy as $destroy targeting $aura;\n  A pass priority;\n  B activate $target ability printed 1;",
        );
    run(&one_left, false);
    run(
        &LIFE
            .replace("  A pass priority;\n", "")
            .replace("B activate $target", "A activate $target"),
        true,
    );
    let sick = LIFE
        .replace(
            "mana A = { white: 1 }",
            "mana A = { white: 2, colorless: 1 }",
        )
        .replace(
            "owner = B; controller = B; zone = battlefield;",
            "owner = A; controller = A; zone = hand;",
        )
        .replace("  A cast $aura", "  A cast $target;\n  A cast $aura")
        .replace("  A pass priority;\n  B activate", "  A activate");
    run(&sick, true);
    run(
        &LIFE.replace("white: 1, colorless: 1", "white: 0, colorless: 2"),
        true,
    );
    run(
        &LIFE.replace(
            "B activate $target ability printed 1;",
            "B activate $target ability printed 1;\n  B activate $target ability printed 1;",
        ),
        true,
    );
    let departing = LIFE
        .replace(
            "definitions {\n",
            &format!("definitions {{\n{}", destroy_definition("enchantment")),
        )
        .replace(
            "mana B = { white: 1, colorless: 1 }",
            "mana B = { white: 2, colorless: 1 }",
        )
        .replace(
            "B activate $target ability printed 1;",
            "B cast @destroy as $destroy targeting $aura;\n  A pass priority;\n  B activate $target ability printed 1;",
        );
    run(&departing, true);
    for color in ["white", "blue", "black", "red", "green"] {
        run(
            &MANA
                .replace("colored red 1", &format!("colored {color} 1"))
                .replace("colors = [red]", &format!("colors = [{color}]"))
                .replace("producing red", &format!("producing {color}")),
            false,
        );
    }
    let sick = MANA
        .replace("zone = battlefield;", "zone = hand;")
        .replace("  A cast $aura", "  A cast $target;\n  A cast $aura");
    run(&sick.replace("  A cast $spell;\n", ""), true);
    run(
        &MANA
            .replace(
                "producing red;",
                "producing red;\n  A activate $target ability printed 1 producing red;",
            )
            .replace("  A cast $spell;\n", ""),
        true,
    );
}

fn tapped(result: &ExecutedFixture, alias: &str) -> bool {
    let vizier_magic::state::ObjectRole::Permanent(permanent) = &result
        .fixture
        .engine
        .state()
        .objects()
        .get(result.fixture.objects[alias])
        .unwrap()
        .role
    else {
        panic!("expected permanent");
    };
    permanent.tapped
}
