//! Oracle-card counterexamples complement the canonical positive set cases.
//! These compose existing protection, exalted, regeneration and exert owners.
//! Recipient admission remains unverified on this lane's native base.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const GLORY: &str = include_str!("../../../compliance/cases/sets/M13/knight-of-glory.mtg");
const INFAMY: &str = include_str!("../../../compliance/cases/sets/M13/knight-of-infamy.mtg");
const DEAD: &str = include_str!("../../../compliance/cases/sets/M13/duty-bound-dead.mtg");
// Free typed destruction isolates shield payment, stacking and cleanup.
const DEAD_MUTATION: &str = include_str!("testdata/duty-bound-dead-mutation.mtg");
const CHARGER: &str = include_str!("../../../compliance/cases/sets/ALA/rhox-charger.mtg");
const RITUALIST: &str = include_str!("testdata/oasis-ritualist-original.mtg");

#[test]
fn encampments_fund_the_same_spell_with_colorless_and_green() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "survivors-encampment-combined-payment",
        include_bytes!("testdata/survivors-encampment-combined-payment-original.mtg"),
        include_str!("testdata/survivors-encampment-combined-payment-original.check"),
    )]);
}

#[test]
fn firebending_does_not_fund_a_spell_at_fixed_zero() {
    let source = include_str!("testdata/firebending-zero-original.mtg");
    let prefix = source.replace("  A cast $spend;\n", "");
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        &prefix,
        "legal;\n$spend.zone = A.hand;\nstack.objects = [];",
    );
    let mut execute = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = execute(
        source.as_bytes(),
        "firebending-zero",
        crate::ExecutionPath::Native,
    );
    assert_eq!(native.code, 1);
    assert_eq!(String::from_utf8_lossy(&native.output).trim(), "cannot_pay");
    let recipient = execute(
        source.as_bytes(),
        "firebending-zero",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        recipient.code,
        1,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
}

#[test]
fn firebending_keeps_two_instances_on_one_attacker() {
    let compiler = CasePackCompiler::for_named_cards(&[]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/firebending-multiple-original.mtg"),
        include_str!("testdata/firebending-multiple-original.check"),
    );
}

fn actions(source: &str, body: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {body} }}")
}

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Knight of Glory",
            "Knight of Infamy",
            "Duty-Bound Dead",
            "Rhox Charger",
            "Dwarven Trader",
            "Oasis Ritualist",
            "Balduvian Bears",
            "Lightning Bolt",
            "Murder",
            "Raging Goblin",
            "Swords to Plowshares",
            "Dune Beetle",
            "Ageless Guardian",
            "Earthquake",
            "Curious Obsession",
            "Deathlace",
            "Purelace",
            "Unholy Strength",
            "Holy Strength",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, category: CaseCategory) -> String {
    let parsed = parse_input(source, "exalted-mana-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    assert_eq!(
        result.report.category, category,
        "{:?}\n{source}",
        result.report
    );
    // Rejection of an earlier setup command cannot prove the intended restriction.
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let (last, earlier) = result.report.outcomes.split_last().unwrap();
    assert!(
        earlier.iter().all(|outcome| matches!(
            outcome.result(),
            ActionResult::Committed | ActionResult::Suspended
        )),
        "{:?}",
        result.report
    );
    assert_eq!(
        last.result(),
        if category == CaseCategory::Illegal {
            ActionResult::Rejected
        } else {
            assert!(result.report.replay_checked);
            ActionResult::Committed
        }
    );
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn knights_protection_checks_each_matching_source_and_allows_other_colors() {
    for (source, matching_spell, matching_aura, blocker) in [
        (GLORY, "Murder", "Unholy Strength", "Dune Beetle"),
        (
            INFAMY,
            "Swords to Plowshares",
            "Holy Strength",
            "Ageless Guardian",
        ),
    ] {
        facts(
            &run(source, CaseCategory::Legal),
            &[
                "$knight.zone = battlefield;",
                "$knight.damage = 0;",
                "$knight.power = 3;",
                "$knight.toughness = 2;",
                "$aura.zone = A.graveyard;",
                "$ally.damage = 1;",
                "B.life = 16;",
            ],
        );
        let matching_target = format!(r#"A cast "{matching_spell}" as $spell targeting $knight;"#);
        run(&actions(source, &matching_target), CaseCategory::Illegal);
        facts(
            &run(
                &actions(
                    source,
                    r#"A cast "Lightning Bolt" as $spell targeting $knight;"#,
                ),
                CaseCategory::Legal,
            ),
            &["$knight.zone = A.graveyard;"],
        );
        facts(
            &run(
                &actions(
                    source,
                    r#"A cast "Earthquake" as $mass choosing { variable x = 1; };"#,
                ),
                CaseCategory::Legal,
            ),
            &["$knight.zone = A.graveyard;"],
        );
        let matching_aura = format!(r#"A cast "{matching_aura}" as $aura targeting $knight;"#);
        run(&actions(source, &matching_aura), CaseCategory::Illegal);
        let block = "A attack [$knight] at B hold; B block [$blocker -> $knight];";
        run(&actions(source, block), CaseCategory::Illegal);
        let red_blocker = source.replace(
            &format!(r#"card "{blocker}" as $blocker"#),
            r#"card "Raging Goblin" as $blocker"#,
        );
        run(&actions(&red_blocker, block), CaseCategory::Legal);
    }
}

pub(crate) fn exalted_cards_buff_only_the_controlled_lone_attacker_and_expire() {
    for (source, name, alias, power, toughness) in [
        (GLORY, "Knight of Glory", "knight", 2, 1),
        (INFAMY, "Knight of Infamy", "knight", 2, 1),
        (DEAD, "Duty-Bound Dead", "creature", 0, 2),
        (CHARGER, "Rhox Charger", "charger", 3, 3),
    ] {
        let source = source.replace("state {", r#"state {
  card "Balduvian Bears" as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
  card "Balduvian Bears" as $opponent { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }
"#);
        facts(
            &run(
                &actions(&source, "A attack [$other] at B;"),
                CaseCategory::Legal,
            ),
            &["$other.power = 3;", "$other.toughness = 3;", "B.life = 17;"],
        );
        let base_power = format!("${alias}.power = {power};");
        let base_toughness = format!("${alias}.toughness = {toughness};");
        let together = format!("A attack [${alias}, $other] at B hold;");
        facts(
            &run(&actions(&source, &together), CaseCategory::Legal),
            &[
                &base_power,
                &base_toughness,
                "$other.power = 2;",
                "$other.toughness = 2;",
            ],
        );
        let opponent_turn = source.replace("state {", "state { turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = B; started_with = B; passed = []; }");
        facts(
            &run(
                &actions(&opponent_turn, "B attack [$opponent] at A;"),
                CaseCategory::Legal,
            ),
            &[
                "$opponent.power = 2;",
                "$opponent.toughness = 2;",
                "A.life = 18;",
            ],
        );
        let stacked = source.replace("state {", &format!(
            "state {{ card \"{name}\" as $second {{ owner = A; controller = A; zone = battlefield; }}"
        ));
        let ordered = format!(
            "A attack [$other] at B hold; A choose for ${alias} choice 0 = ordered [1, 2]; A pass priority; B pass priority; A pass priority; B pass priority; B block []; "
        );
        facts(
            &run(&actions(&stacked, &ordered), CaseCategory::Legal),
            &["$other.power = 4;", "$other.toughness = 4;", "B.life = 16;"],
        );
        let expired = format!(
            "A attack [${alias}] at B; A pass priority; B pass priority; A pass priority; B pass priority; B pass priority;"
        );
        let life = format!("B.life = {};", 19 - power);
        facts(
            &run(&actions(&source, &expired), CaseCategory::Legal),
            &[&base_power, &base_toughness, &life, "turn.number = 2;"],
        );
    }
    run(
        &actions(
            CHARGER,
            "A attack [$charger] at B hold; B block [$blocker -> $charger]; A assign combat_damage from $charger = [$blocker: 0, B: 4];",
        ),
        CaseCategory::Illegal,
    );
}

pub(crate) fn duty_bound_regeneration_pays_exact_cost_consumes_one_shield_and_expires() {
    for mana in ["black: 1, colorless: 2", "colorless: 4"] {
        let source = DEAD_MUTATION.replace("black: 1, colorless: 3", mana);
        run(
            &actions(&source, "A activate $creature ability printed 2;"),
            CaseCategory::Illegal,
        );
    }
    let through_combat = DEAD.trim_end().strip_suffix('}').unwrap().to_owned()
        + " A pass priority; B pass priority; }";
    facts(
        &run(&through_combat, CaseCategory::Legal),
        &[
            "B.life = 20;",
            "$creature.zone = battlefield;",
            "$creature.damage = 0;",
        ],
    );
    // Activation alone neither taps nor heals. Destruction consumes exactly one shield.
    facts(
        &run(
            &actions(DEAD_MUTATION, "A activate $creature ability printed 2;"),
            CaseCategory::Legal,
        ),
        &["$creature.tapped = false;", "$creature.damage = 1;"],
    );
    let twice = "A activate $creature ability printed 2; A cast @destroy_creature as $first targeting $creature; A cast @destroy_creature as $second targeting $creature;";
    facts(
        &run(&actions(DEAD_MUTATION, twice), CaseCategory::Legal),
        &["$creature.zone = A.graveyard;"],
    );
    let paid_twice = DEAD_MUTATION.replace("black: 1, colorless: 3", "black: 2, colorless: 6");
    let repeat = "A activate $creature ability printed 2; A activate $creature ability printed 2; A cast @destroy_creature as $first targeting $creature; A choose for $creature choice 0 = 1; A cast @destroy_creature as $second targeting $creature;";
    facts(
        &run(&actions(&paid_twice, repeat), CaseCategory::Legal),
        &[
            "$creature.zone = battlefield;",
            "$creature.tapped = true;",
            "$creature.damage = 0;",
        ],
    );
    let ending = DEAD_MUTATION.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    facts(
        &run(
            &actions(
                &ending,
                "A activate $creature ability printed 2; A pass priority; B pass priority; B cast @destroy_creature as $destroy targeting $creature;",
            ),
            CaseCategory::Legal,
        ),
        &["$creature.zone = A.graveyard;"],
    );
}

pub(crate) fn oasis_mana_amount_colors_tap_cost_and_exert_duration_are_distinct() {
    let restricted = RITUALIST.replace("as $ritualist {", "as $ritualist { tapped = true;");
    for (ability, amount) in [(1, 1), (2, 2)] {
        for color in ["white", "blue", "black", "red", "green"] {
            let source =
                restricted.replace("colored white 1", &format!("colored {color} {amount}"));
            let body = format!(
                "A activate $normal ability printed {ability} producing {color}; A cast @single_white as $spell;"
            );
            facts(
                &run(&actions(&source, &body), CaseCategory::Legal),
                &["$normal.tapped = true;", "$spell.zone = battlefield;"],
            );
        }
        let repeated = format!(
            "A activate $normal ability printed {ability} producing green; A activate $normal ability printed {ability} producing green;"
        );
        run(&actions(&restricted, &repeated), CaseCategory::Illegal);
        let tapped = restricted.replace("as $normal {", "as $normal { tapped = true;");
        run(
            &actions(
                &tapped,
                &format!("A activate $normal ability printed {ability} producing green;"),
            ),
            CaseCategory::Illegal,
        );
        let fresh = restricted
            .replace(
                "mana A = { green: 0 };",
                "mana A = { colorless: 3, green: 1 };",
            )
            .replacen(
                "zone = battlefield; controlled_since = before_current_turn;",
                "zone = hand;",
                1,
            );
        run(
            &actions(
                &fresh,
                &format!(
                    "A cast $normal; A activate $normal ability printed {ability} producing green;"
                ),
            ),
            CaseCategory::Illegal,
        );
    }
    run(
        &actions(
            &restricted,
            "A activate $normal ability printed 1 producing red; A cast @double_red as $spell;",
        ),
        CaseCategory::Illegal,
    );
    let mixed = restricted.replace("colored red 2", "colored red 1, colored green 1");
    run(
        &actions(
            &mixed,
            "A activate $normal ability printed 2 producing red; A cast @double_red as $spell;",
        ),
        CaseCategory::Illegal,
    );
    facts(
        &run(RITUALIST, CaseCategory::Legal),
        &["$normal.tapped = false;", "$ritualist.tapped = true;"],
    );
    let later = RITUALIST.trim_end().strip_suffix('}').unwrap().to_owned()
        + " B attack [] at A; A attack [] at B; }";
    facts(
        &run(&later, CaseCategory::Legal),
        &["$normal.tapped = false;", "$ritualist.tapped = false;"],
    );
}
