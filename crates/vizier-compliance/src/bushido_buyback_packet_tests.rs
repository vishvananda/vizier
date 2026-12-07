// Packet recipient review: these cards compose the existing Oracle compiler,
// typed content, and MTG combat, regeneration, counter and buyback owners.
// No production representation, visibility, continuation, cost or action changes.
// Native positive proof: the eight assigned set cases; negative proof: the
// protection, Samurai target, regeneration payment and buyback tests below,
// plus the linked bushido-expiry and protection/buyback foundation cases.
// PlayerView admission at initial, choice, zone-change and resolution boundaries
// remains unverified on the pre-repin lane; native replay is not recipient proof.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const CRUELTY: &str = include_str!("../../../compliance/cases/sets/SOK/hand-of-cruelty.mtg");
const HONOR: &str = include_str!("../../../compliance/cases/sets/SOK/hand-of-honor.mtg");
// These probes vary the exact mana left after the regeneration activation.
const ISAO: &str = include_str!("testdata/isao-enlightened-bushi-regeneration-mutation.mtg");
const WHISPERS: &str = include_str!("../../../compliance/cases/sets/TMP/whispers-of-the-muse.mtg");
const NUMAI: &str = include_str!("testdata/numai-outcast-regeneration-mutation.mtg");
const KURO: &str = include_str!("testdata/kuro-s-taken-regeneration-mutation.mtg");

fn compiler() -> CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Hand of Cruelty",
                "Hand of Honor",
                "Regal Unicorn",
                "Dreg Reaver",
                "Crimson Kobolds",
                "Swords to Plowshares",
                "Murder",
                "Lightning Bolt",
                "Isao, Enlightened Bushi",
                "Whispers of the Muse",
                "Numai Outcast",
                "Kuro's Taken",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ])
            .unwrap()
        })
        .clone()
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "bushido-buyback-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, expected, "{:?}", executed.report);
    // An illegal case must reach its last action, rather than fail in setup.
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let prior = executed.report.outcomes.len().saturating_sub(1);
    assert!(executed.report.outcomes[..prior].iter().all(|outcome| {
        outcome.result() == proto::ActionResult::Committed
            || outcome.result() == proto::ActionResult::Suspended
    }));
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

pub(crate) fn protection_rejects_only_matching_targets_and_blockers() {
    for (source, matching_spell, matching_blocker) in [
        (CRUELTY, "Swords to Plowshares", "Regal Unicorn"),
        (HONOR, "Murder", "Dreg Reaver"),
    ] {
        let source = source.replace(
            "state {",
            "state {\n  mana A = { white: 1, black: 2, red: 1, colorless: 1 };",
        );
        let target = actions(
            &source,
            &format!(r#"  A cast "{matching_spell}" as $destroy targeting $hand;"#),
        );
        run(&target, CaseCategory::Illegal);
        let legal = run(
            &target.replace(matching_spell, "Lightning Bolt"),
            CaseCategory::Legal,
        );
        assert!(legal.contains("$hand.zone = B.graveyard;"));

        let (before_blocker, blocker_and_rest) = source.split_once(" as $matching {").unwrap();
        let before_blocker =
            before_blocker.replace("owner = B; controller = B;", "owner = A; controller = A;");
        let blocker_and_rest = blocker_and_rest.replacen(
            "owner = A; controller = A;",
            "owner = B; controller = B;",
            1,
        );
        let blocker = format!("{before_blocker} as $matching {{{blocker_and_rest}");
        let blocker = actions(
            &blocker,
            "  A attack [$hand] at B hold;\n  B block [$matching -> $hand];",
        );
        run(&blocker, CaseCategory::Illegal);
        run(
            &blocker.replace(matching_blocker, "Crimson Kobolds"),
            CaseCategory::Legal,
        );
    }
}

pub(crate) fn isao_regenerates_only_samurai_including_itself_and_opponents() {
    let source = actions(
        ISAO,
        "  A cast $isao_spell;\n  A activate $isao_spell ability printed 3 targeting $samurai;\n  A cast @destroy as $destroy targeting $samurai;",
    );
    let legal = run(&source, CaseCategory::Legal);
    assert!(legal.contains("$samurai.zone = battlefield;"));
    assert!(legal.contains("$samurai.tapped = true;"));
    let wrong_type = actions(
        &source.replace("subtypes = [samurai];", "subtypes = [rat];"),
        "  A cast $isao_spell;\n  A activate $isao_spell ability printed 3 targeting $samurai;",
    );
    run(&wrong_type, CaseCategory::Illegal);
    for target in ["isao_spell", "isao"] {
        let source = source.replace("targeting $samurai", &format!("targeting ${target}"));
        let legal = run(&source, CaseCategory::Legal);
        assert!(legal.contains(&format!("${target}.zone = battlefield;")));
        assert!(legal.contains(&format!("${target}.tapped = true;")));
    }
    let insufficient = actions(
        &ISAO.replace("red: 4", "red: 3"),
        "  A cast $isao_spell;\n  A activate $isao_spell ability printed 3 targeting $samurai;",
    );
    run(&insufficient, CaseCategory::Illegal);
}

pub(crate) fn regeneration_requires_mana_and_life_and_replaces_only_one_destruction() {
    for (source, alias) in [(NUMAI, "outcast"), (KURO, "kuro")] {
        let activation = format!("  A activate ${alias} ability printed 2;");
        let legal = actions(
            source,
            &format!(
                "{activation}\n  A cast @destroy as $first targeting ${alias};\n  A cast @destroy as $second targeting ${alias};"
            ),
        );
        let text = run(&legal, CaseCategory::Legal);
        assert!(text.contains(&format!("${alias}.zone = A.graveyard;")));
        let insufficient = actions(&source.replace("black: 1", "black: 0"), &activation);
        run(&insufficient, CaseCategory::Illegal);
    }
    let activation = "  A activate $outcast ability printed 2;";
    run(
        &actions(
            &KURO.replace("red: 1", "red: 0"),
            "  A activate $kuro ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(&NUMAI.replace("life = 20", "life = 4"), activation),
        CaseCategory::Illegal,
    );
    let repeated = actions(
        &NUMAI.replace("black: 1", "black: 2"),
        &format!(
            "{activation}\n{activation}\n  A cast @destroy as $first targeting $outcast;\n  A choose for $outcast choice 0 = 1;\n  A cast @destroy as $second targeting $outcast;"
        ),
    );
    let text = run(&repeated, CaseCategory::Legal);
    assert!(text.contains("A.life = 10;"));
    assert!(text.contains("$outcast.zone = battlefield;"));
    assert!(text.contains("$outcast.tapped = true;"));
}

pub(crate) fn whispers_buyback_costs_five_and_returns_only_on_resolution() {
    let paid = actions(
        &WHISPERS.replace("blue: 20", "blue: 6"),
        "  A cast $whispers choosing { choice 0 = true; };",
    );
    let text = run(&paid, CaseCategory::Legal);
    assert!(text.contains("$whispers.zone = A.hand;"));
    let drawn = ["first_draw", "second_draw"]
        .into_iter()
        .filter(|alias| text.contains(&format!("${alias}.zone = A.hand;")))
        .count();
    assert_eq!(drawn, 1);
    let text = run(
        &actions(
            &WHISPERS.replace("blue: 20", "blue: 1"),
            "  A cast $whispers;",
        ),
        CaseCategory::Legal,
    );
    assert!(text.contains("$whispers.zone = A.graveyard;"));
    run(&paid.replace("blue: 6", "blue: 5"), CaseCategory::Illegal);
    let countered = WHISPERS.replace("state {", "state {\n  mana B = { blue: 2 };");
    let countered = actions(
        &countered,
        "  A cast $whispers hold choosing { choice 0 = true; };\n  A pass priority;\n  B cast \"Counterspell\" as $counter targeting $whispers;",
    );
    let text = run(&countered, CaseCategory::Legal);
    assert!(text.contains("$whispers.zone = A.graveyard;"));
    assert!(text.contains("$first_draw.zone = A.library;"));
    assert!(text.contains("$second_draw.zone = A.library;"));
}
