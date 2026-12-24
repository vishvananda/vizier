//! Counterexamples retain each catalog card's Oracle abilities and alter only
//! payment, combat declarations, targets, or the surrounding fixture state.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const VELOCITY: &str = include_str!("testdata/sets-THB-escape-velocity-mutation.mtg");
const EYES: &str = include_str!("testdata/sets-THB-sentinel-s-eyes-mutation.mtg");
const FAVOR: &str = include_str!("testdata/sets-THB-mogis-s-favor-mutation.mtg");
const SAGE: &str = include_str!("testdata/sets-CON-frontline-sage-mutation.mtg");
const ARCHER: &str = include_str!("testdata/sets-ALA-dawnray-archer-mutation.mtg");
const SORCERER: &str = include_str!("testdata/sets-ALA-sighted-caste-sorcerer-mutation.mtg");
const PRIDEMAGE: &str = include_str!("testdata/sets-ARB-qasali-pridemage-mutation.mtg");

fn run(source: &str, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Escape Velocity",
            "Sentinel's Eyes",
            "Mogis's Favor",
            "Frontline Sage",
            "Dawnray Archer",
            "Sighted-Caste Sorcerer",
            "Bilbo's Deadly Slice",
            "Qasali Pridemage",
            "Urza's Bauble",
            "Mountain",
            "Island",
            "Plains",
            "Swamp",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "escape-exalted-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    assert_eq!(
        result.report.category, expected,
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}\n{source}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(result.report.outcomes[..preceding].iter().all(|outcome| {
        matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )
    }));
    if expected == CaseCategory::Illegal {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        return result.report.diagnostic.unwrap_or_default();
    }
    assert!(result.report.replay_checked);
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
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

pub(crate) fn escape_auras_require_exact_other_cards_mana_and_creature_targets() {
    let cast = "A cast $aura choosing { target_group 1 = [$host]; exile = $f1; exile = $f2; };";
    for (source, mana, short_mana, color) in [
        (VELOCITY, "red: 3", "red: 1", "red: 0, blue: 3"),
        (EYES, "white: 1", "white: 0", "white: 0, blue: 1"),
        (FAVOR, "black: 4", "black: 2", "black: 0, blue: 4"),
    ] {
        let source = source.replace(
            "controller = A; zone = hand;",
            "controller = A; zone = graveyard;",
        );
        let source = if source.contains("as $host { owner = A; zone = hand;") {
            source.replace("as $host { owner = A; zone = hand;", "as $host { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn;")
        } else {
            source
        };
        let source = actions(&source, cast);
        facts(
            &run(&source, CaseCategory::Legal),
            &[
                "$aura.zone = battlefield;",
                "$f1.zone = exile;",
                "$f2.zone = exile;",
            ],
        );
        for invalid in [
            source.replace("exile = $f1;", "exile = $aura;"),
            source.replace("exile = $f2;", "exile = $f1;"),
            source.replace("exile = $f2;", ""),
            source.replace("as $f2 { owner = A;", "as $f2 { owner = B;"),
            source.replace(mana, short_mana),
            source.replace(mana, color),
        ] {
            run(&invalid, CaseCategory::Illegal);
        }
        let artifact = source.replace(
            "state {",
            "state { card \"Urza's Bauble\" as $artifact { owner = A; controller = A; zone = battlefield; }",
        );
        run(
            &artifact.replace("[$host]", "[$artifact]"),
            CaseCategory::Illegal,
        );
        let hand = source.replace(
            "controller = A; zone = graveyard;",
            "controller = A; zone = hand;",
        );
        facts(
            &run(
                &actions(&hand, "A cast $aura targeting $host;"),
                CaseCategory::Legal,
            ),
            &[
                "$aura.zone = battlefield;",
                "$f1.zone = A.graveyard;",
                "$f2.zone = A.graveyard;",
            ],
        );
    }
    run(
        &actions(
            VELOCITY,
            "A cast $device; A activate $device ability printed 1;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(VELOCITY, "A cast $host; A attack [$host] at B;"),
        CaseCategory::Illegal,
    );
    run(VELOCITY, CaseCategory::Legal);
}

pub(crate) fn exalted_requires_own_lone_attacker_and_expires_for_each_catalog_source() {
    for (source, alias, base_power, base_toughness) in [
        (SAGE, "sage", 0, 1),
        (ARCHER, "archer", 1, 1),
        (SORCERER, "sorcerer", 1, 1),
        (PRIDEMAGE, "pridemage", 2, 2),
    ] {
        let attacker = source
            .lines()
            .find(|line| line.contains("as $attacker {"))
            .unwrap();
        let two = source.replace(
            attacker,
            &format!("{attacker}\n{}", attacker.replace("$attacker", "$second")),
        );
        let base = i32::from(alias != "archer");
        facts(
            &run(
                &actions(&two, "A attack [$attacker, $second] at B hold;"),
                CaseCategory::Legal,
            ),
            &[
                &format!("$attacker.power = {base};"),
                &format!("$second.power = {base};"),
                "stack.objects = [];",
            ],
        );
        let own_source = source
            .lines()
            .find(|line| line.contains(&format!("as ${alias} {{")))
            .unwrap();
        let opponent = source.replace(
            own_source,
            &own_source.replace("controller = A", "controller = B"),
        );
        facts(
            &run(
                &actions(&opponent, "A attack [$attacker] at B;"),
                CaseCategory::Legal,
            ),
            &[&format!("$attacker.power = {base};")],
        );
        let attack = format!("A attack [${alias}] at B;");
        facts(
            &run(&actions(source, &attack), CaseCategory::Legal),
            &[
                &format!("${alias}.power = {};", base_power + 1),
                &format!("${alias}.toughness = {};", base_toughness + 1),
                &format!("B.life = {};", 19 - base_power),
            ],
        );
        let cleanup =
            format!("{attack} A pass priority; B pass priority; A pass priority; B pass priority;");
        facts(
            &run(&actions(source, &cleanup), CaseCategory::Legal),
            &[
                &format!("${alias}.power = {base_power};"),
                &format!("${alias}.toughness = {base_toughness};"),
                "turn.active_player = B;",
            ],
        );
    }
}

pub(crate) fn catalog_activations_enforce_costs_target_domains_and_shroud_scope() {
    let sage = actions(
        SAGE,
        "A activate $sage ability printed 2; A choose for $sage choice 0 = $kept;",
    );
    facts(
        &run(&sage, CaseCategory::Legal),
        &[
            "$kept.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
            "$sage.tapped = true;",
        ],
    );
    run(
        &actions(SAGE, "A activate $sage ability printed 2;").replace("blue: 1", "blue: 0"),
        CaseCategory::Illegal,
    );
    let new_sage = SAGE
        .replace(
            "as $sage { owner = A; controller = A; zone = battlefield;",
            "as $sage { owner = A; controller = A; zone = hand;",
        )
        .replace("blue: 1", "blue: 4");
    run(
        &actions(
            &new_sage,
            "A cast $sage; A activate $sage ability printed 2;",
        ),
        CaseCategory::Illegal,
    );
    let repeated = actions(
        &SAGE.replace("blue: 1", "blue: 2"),
        "A activate $sage ability printed 2; A choose for $sage choice 0 = $drawn; A activate $sage ability printed 2;",
    );
    run(&repeated, CaseCategory::Illegal);
    for target in ["$archer", "A"] {
        run(
            &actions(
                ARCHER,
                &format!("A activate $archer ability printed 2 targeting {target};"),
            ),
            CaseCategory::Illegal,
        );
    }
    let plains =
        "card \"Plains\" as $a_plains_1 { owner = A; controller = A; zone = battlefield; }";
    assert!(ARCHER.contains(plains));
    let ping = "A attack [$attacker] at B hold; B block [$blocker -> $attacker]; A activate $archer ability printed 2 targeting $blocker;";
    run(&actions(ARCHER, ping), CaseCategory::Legal);
    run(
        &actions(&ARCHER.replace(plains, ""), ping),
        CaseCategory::Illegal,
    );
    // The declared mana pays the cast. The Plains stays for the later ability.
    let archer = ARCHER
        .replace(
            "as $archer { owner = A; controller = A; zone = battlefield;",
            "as $archer { owner = A; controller = A; zone = hand;",
        )
        .replace("state {", "state {\n  mana A = { white: 1, blue: 3 };");
    assert!(archer.contains("zone = hand;") && archer.contains("blue: 3"));
    run(
        &actions(&archer, &format!("A cast $archer; {ping}")),
        CaseCategory::Illegal,
    );
    let destroy = "A activate $pridemage ability printed 2 choosing { sacrifice = $pridemage; target_group 1 = [$target]; };";
    let artifact = PRIDEMAGE.replace("types = [enchantment]", "types = [artifact]");
    facts(
        &run(&actions(&artifact, destroy), CaseCategory::Legal),
        &[
            "$pridemage.zone = A.graveyard;",
            "$target.zone = B.graveyard;",
        ],
    );
    run(
        &actions(
            PRIDEMAGE,
            &destroy.replace("sacrifice = $pridemage", "sacrifice = $attacker"),
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(PRIDEMAGE, &destroy.replace("[$target]", "[$attacker]")),
        CaseCategory::Illegal,
    );
    run(
        &actions(PRIDEMAGE, destroy).replace("green: 1", "green: 0"),
        CaseCategory::Illegal,
    );
    let sorcerer = SORCERER
        .replace(
            "state {",
            "state { card \"Bilbo's Deadly Slice\" as $friendly { owner = A; zone = hand; }",
        )
        .replace(
            "mana A = { blue: 1 };",
            "mana A = { blue: 1, black: 2, colorless: 1 };",
        );
    for removal in [
        "A cast $friendly targeting $sorcerer;",
        "A pass priority; B cast $removal targeting $sorcerer;",
    ] {
        run(
            &actions(
                &sorcerer,
                &format!("A activate $sorcerer ability printed 2; {removal}"),
            ),
            CaseCategory::Illegal,
        );
    }
    facts(
        &run(
            &actions(
                SORCERER,
                "A activate $sorcerer ability printed 2; A pass priority; B cast $removal targeting $attacker;",
            ),
            CaseCategory::Legal,
        ),
        &[
            "$attacker.zone = A.graveyard;",
            "$sorcerer.zone = battlefield;",
        ],
    );
    run(
        &actions(SORCERER, "A activate $sorcerer ability printed 2;").replace("blue: 1", "blue: 0"),
        CaseCategory::Illegal,
    );
}
