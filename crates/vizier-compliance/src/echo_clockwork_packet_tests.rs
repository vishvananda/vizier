//! Packet review: Oracle cards compose existing typed echo payment, keyword,
//! counter, combat-participation and upkeep-restriction shapes. The adapter
//! repair forwards `CostPayment` group cancellation to the existing engine owner
//! `game/resolution_object_payment.rs`; it adds no rules or serialized shape.
//! Positive proof: `foundation.turn.echo_sacrifice_lands_cost`. Decline proof:
//! `foundation.turn.echo_sacrifice_lands_declined`. Tests also cover wrong authority
//! and mandatory-group refusal. Recipient support is unverified on this lane;
//! native execution and replay here do not establish `PlayerView` admission.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const STEED: &str = include_str!("testdata/clockwork-steed-probe.mtg");
const SWARM: &str = include_str!("testdata/clockwork-swarm-probe.mtg");
const LIZARD: &str = include_str!("testdata/vug-lizard-probe.mtg");
const CENTAURS: &str = include_str!("../../../compliance/cases/sets/USG/citanul-centaurs.mtg");
const TROLL: &str = include_str!("../../../compliance/cases/sets/USG/albino-troll.mtg");
const GUARD: &str = include_str!("testdata/cradle-guard-probe.mtg");
const HEADLINER: &str = include_str!("../../../compliance/cases/sets/MH2/rakdos-headliner.mtg");
const SURGER: &str = include_str!("../../../compliance/cases/sets/FUT/skizzik-surger.mtg");

fn run(source: &str, name: &str, category: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Clockwork Steed",
            "Clockwork Swarm",
            "Vug Lizard",
            "Citanul Centaurs",
            "Albino Troll",
            "Cradle Guard",
            "Rakdos Headliner",
            "Skizzik Surger",
            "Ornithopter",
            "Wall of Stone",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "echo-clockwork-packet.mtg").unwrap();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &[name.to_owned()])
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    // Require the entire prefix: illegal observations alone cannot identify
    // which action failed. Legal executions additionally prove native replay.
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report,
    );
    assert_eq!(executed.report.category, category, "{:?}", executed.report);
    let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                    | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
        return serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
    }
    String::new()
}

fn facts(actual: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            actual.lines().any(|line| line == *fact),
            "missing {fact}\n{actual}"
        );
    }
}

fn prefix(source: &str, final_action: &str) -> String {
    format!("{}}}\n", source.rsplit_once(final_action).unwrap().0)
}

fn clockwork(source: &str, name: &str) {
    let actual = run(source, name, CaseCategory::Legal);
    facts(
        &actual,
        &[
            "$attacker.counter[\"+1/+0\"] = 4;",
            "$blocker.counter[\"+1/+0\"] = 3;",
            "$entered.counter[\"+1/+0\"] = 4;",
            "$idle.counter[\"+1/+0\"] = 4;",
            "$attacker.tapped = true;",
            "$blocker.tapped = true;",
            "$entered.tapped = true;",
        ],
    );
}

pub(crate) fn steed_entry_combat_and_upkeep_choices() {
    clockwork(STEED, "Clockwork Steed");
}

pub(crate) fn swarm_entry_combat_and_upkeep_choices() {
    clockwork(SWARM, "Clockwork Swarm");
}

pub(crate) fn mountainwalk_rejects_only_after_echo_and_allows_blocks_without_a_mountain() {
    run(LIZARD, "Vug Lizard", CaseCategory::Illegal);
    let paid = prefix(LIZARD, "  B attack [$walker] at A hold;");
    facts(
        &run(&paid, "Vug Lizard", CaseCategory::Legal),
        &["$walker.zone = battlefield;"],
    );
    let without_mountain = LIZARD.replace(
        "card \"Mountain\" as $mountain",
        "card \"Forest\" as $mountain",
    );
    run(&without_mountain, "Vug Lizard", CaseCategory::Legal);
}

pub(crate) fn shroud_rejects_only_after_echo_and_also_protects_against_its_controller() {
    run(CENTAURS, "Citanul Centaurs", CaseCategory::Illegal);
    let paid = prefix(CENTAURS, "  B pass priority;\n  A activate $black_one");
    facts(
        &run(&paid, "Citanul Centaurs", CaseCategory::Legal),
        &["$centaurs.zone = battlefield;"],
    );
    let own_target = paid.replace(
        "state {",
        r#"state {
  card "Swamp" as $first_mana { owner = B; zone = battlefield; }
  card "Swamp" as $second_mana { owner = B; zone = battlefield; }
  card "Swamp" as $third_mana { owner = B; zone = battlefield; }"#,
    );
    let own_target = format!(
        r#"{} B activate $first_mana ability printed 1;
  B activate $second_mana ability printed 1;
  B activate $third_mana ability printed 1;
  B cast "Murder" as $destroy targeting $centaurs; }}"#,
        own_target.trim_end().strip_suffix('}').unwrap()
    );
    run(&own_target, "Citanul Centaurs", CaseCategory::Illegal);
}

pub(crate) fn troll_pays_echo_then_regenerates_or_declines_echo() {
    run(TROLL, "Albino Troll", CaseCategory::Legal);
    let declined = prefix(TROLL, "  B payment auto;")
        .trim_end()
        .strip_suffix('}')
        .unwrap()
        .to_owned()
        + "  B payment cancel;\n}\n";
    facts(
        &run(&declined, "Albino Troll", CaseCategory::Legal),
        &["$troll.zone = B.graveyard;"],
    );
}

pub(crate) fn cradle_guard_pays_its_mana_echo_or_is_sacrificed_before_combat() {
    run(GUARD, "Cradle Guard", CaseCategory::Legal);
    let declined = prefix(GUARD, "  A payment auto;")
        .trim_end()
        .strip_suffix('}')
        .unwrap()
        .to_owned()
        + "  A payment cancel;\n}\n";
    facts(
        &run(&declined, "Cradle Guard", CaseCategory::Legal),
        &["$attacker.zone = A.graveyard;"],
    );
}

pub(crate) fn headliner_echo_can_be_declined_without_discarding() {
    let declined = HEADLINER.replace(
        "B choose for $echo_source choice 0 = $discard;",
        "B cancel decision;",
    );
    facts(
        &run(&declined, "Rakdos Headliner", CaseCategory::Legal),
        &[
            "$echo_source.zone = B.graveyard;",
            "$discard.zone = B.hand;",
            "B.life = 17;",
        ],
    );
}

pub(crate) fn surger_echo_can_be_declined_without_sacrificing_lands() {
    let declined = SURGER.replace(
        "B choose for $echo_source choice 0 = [$first, $second];",
        "B cancel decision;",
    );
    facts(
        &run(&declined, "Skizzik Surger", CaseCategory::Legal),
        &[
            "$echo_source.zone = B.graveyard;",
            "$first.zone = battlefield;",
            "$second.zone = battlefield;",
        ],
    );
}

fn clockwork_block(source: &str, name: &str, forbidden_card: &str) {
    let source = source.split_once("actions {").unwrap().0.to_owned()
        + "actions {\n  A attack [$idle] at B hold;\n  B block [$opponent -> $idle];\n}\n";
    let actual = run(&source, name, CaseCategory::Legal);
    facts(
        &actual,
        &[
            "$idle.counter[\"+1/+0\"] = 3;",
            "$attacker.counter[\"+1/+0\"] = 4;",
            "$blocker.counter[\"+1/+0\"] = 4;",
            "$opponent.damage = 4;",
        ],
    );
    let original = "card \"Fortress Crab\" as $opponent";
    assert!(source.contains(original), "printed blocker anchor");
    let forbidden = source.replace(original, &format!("card \"{forbidden_card}\" as $opponent"));
    assert_ne!(source, forbidden, "the forbidden blocker must change");
    run(&forbidden, name, CaseCategory::Illegal);
}

pub(crate) fn steed_rejects_artifact_creatures_but_allows_other_blockers() {
    clockwork_block(STEED, "Clockwork Steed", "Ornithopter");
}

pub(crate) fn swarm_rejects_walls_but_allows_other_blockers() {
    clockwork_block(SWARM, "Clockwork Swarm", "Wall of Stone");
}

fn clockwork_timing(source: &str, name: &str) {
    let source = source.split_once("actions {").unwrap().0.to_owned()
        + "actions {\n  A activate $idle ability printed 4 choosing { variable x = 0; };\n}\n";
    run(&source, name, CaseCategory::Illegal);
    let upkeep = source.replace(
        "phase = precombat_main; step = none;",
        "phase = beginning; step = upkeep;",
    );
    let paid_upkeep = upkeep.replace(
        "choosing { variable x = 0; };",
        "choosing { variable x = 0; };\n  A variables y = 0;",
    );
    let actual = run(&paid_upkeep, name, CaseCategory::Legal);
    facts(
        &actual,
        &["$idle.tapped = true;", "$idle.counter[\"+1/+0\"] = 4;"],
    );
    let opponents_upkeep = upkeep.replace("active = A;", "active = B;");
    run(&opponents_upkeep, name, CaseCategory::Illegal);
}

pub(crate) fn steed_activation_requires_its_controllers_upkeep_even_when_x_is_zero() {
    clockwork_timing(STEED, "Clockwork Steed");
}

pub(crate) fn swarm_activation_requires_its_controllers_upkeep_even_when_x_is_zero() {
    clockwork_timing(SWARM, "Clockwork Swarm");
}

pub(crate) fn sacrifice_payment_cancellation_requires_its_decision_authority() {
    let wrong_actor = SURGER.replace(
        "B choose for $echo_source choice 0 = [$first, $second];",
        "A cancel decision;",
    );
    run(&wrong_actor, "Skizzik Surger", CaseCategory::Illegal);
}

pub(crate) fn cleanup_discard_remains_mandatory() {
    const SOURCE: &str = include_str!(
        "../../../compliance/cases/foundation/07-turn/cleanup-discard-cannot-be-cancelled.mtg"
    );
    run(SOURCE, "Skizzik Surger", CaseCategory::Illegal);
}

fn next_upkeep(source: &str, player: &str) -> String {
    let source = source.replace(
        "state {",
        &format!(
            "state {{\n  card \"Mountain\" as $second_draw {{ owner = {player}; zone = library; }}"
        ),
    );
    let (first, second) = if player == "A" {
        ("A", "B")
    } else {
        ("B", "A")
    };
    source.trim_end().strip_suffix('}').unwrap().to_owned()
        + &format!(
            "  {first} attack [] at {second};\n  {second} attack [] at {first};\n  {first} attack [] at {second};\n}}\n"
        )
}

pub(crate) fn headliner_echo_is_due_once_after_control_begins() {
    let source = HEADLINER
        .replace("  A cast \"Rakdos Headliner\" as $haste;\n", "")
        .replace("A attack [$haste]", "A attack []");
    facts(
        &run(
            &next_upkeep(&source, "B"),
            "Rakdos Headliner",
            CaseCategory::Legal,
        ),
        &[
            "$echo_source.zone = battlefield;",
            "$discard.zone = B.graveyard;",
        ],
    );
}

pub(crate) fn surger_echo_is_due_once_after_control_begins() {
    let source = SURGER
        .replace("  A cast \"Skizzik Surger\" as $haste;\n", "")
        .replace("A attack [$haste]", "A attack []");
    facts(
        &run(
            &next_upkeep(&source, "B"),
            "Skizzik Surger",
            CaseCategory::Legal,
        ),
        &[
            "$echo_source.zone = battlefield;",
            "$first.zone = B.graveyard;",
            "$second.zone = B.graveyard;",
        ],
    );
}

pub(crate) fn surger_cannot_pay_two_lands_with_one_land_and_a_creature() {
    let source = SURGER
        .replace(
            "card \"Mountain\" as $second",
            "card \"Clockwork Steed\" as $second",
        )
        .replace(
            "  B choose for $echo_source choice 0 = [$first, $second];\n",
            "",
        );
    facts(
        &run(&source, "Skizzik Surger", CaseCategory::Legal),
        &[
            "$echo_source.zone = B.graveyard;",
            "$first.zone = battlefield;",
            "$second.zone = battlefield;",
        ],
    );
}

// The printed Ticking Gnomes case covers artifact Echo; retain the exact
// hypothetical colored artifact payment separately.
#[test]
fn colored_artifact_echo_payment_agrees_through_both_recipients() {
    let source = include_bytes!("testdata/echo-colored-artifact.mtg");
    let check = include_str!("testdata/echo-colored-artifact.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "echo-colored-artifact",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "echo-colored-artifact",
        crate::ExecutionPath::PlayerView,
    );
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(recipient.code, 0, "{:?}", recipient.output);
    assert_eq!(output.as_bytes(), recipient.output.as_slice());
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}
