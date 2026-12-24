use crate::attached_effect_packet_tests::compiler;
use crate::*;

const COST: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/attached-cost-power-mass-damage.mtg"
);
const WARD: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/attached-power-blocker-and-source-shield.mtg"
);
const COUNTER: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/granting-counter-damage.mtg");
const COUNTER_COPIES_ORIGINAL: &str =
    include_str!("testdata/granting-counter-independent-copies-original.mtg");
const COUNTER_COPIES_ORIGINAL_CHECK: &str =
    include_str!("testdata/granting-counter-independent-copies-original.check");

fn run(source: &str) -> (ExecutedFixture, String) {
    let parsed = parse_input(source, "aura-counter-damage.mtg").unwrap();
    let pack = compiler::get().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}: {:?}",
        input.header,
        result.report
    );
    assert!(result.report.replay_checked);
    let observed = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    (result, observed)
}

pub(crate) fn optional_upkeep_counter_can_be_declined() {
    let source = COUNTER.replace("choice 0 = $archery;", "choice 0 = [];");
    let (_, observed) = run(&source);
    assert!(
        !observed.contains("$archery.counter[\"arrow\"]"),
        "{observed}"
    );
    assert!(observed.contains("$attacker.damage = 0;"), "{observed}");
}

pub(crate) fn source_shield_ignores_other_recipients_and_consumes_one_event() {
    // Three activations cost nine mana, so B needs three more Mountains.
    let lands = WARD.replace(
        "state {",
        "state {\n  card \"Mountain\" as $b_mountain_7 { owner = B; controller = B; zone = battlefield; }\n  card \"Mountain\" as $b_mountain_8 { owner = B; controller = B; zone = battlefield; }\n  card \"Mountain\" as $b_mountain_9 { owner = B; controller = B; zone = battlefield; }",
    );
    assert_ne!(lands, WARD);
    let source = lands.replace(
        "as $attacker { counters = {\"+1/+1\": 1}",
        "as $attacker { counters = {\"+1/+1\": 10}",
    )
        .replace("  B activate $pinger ability printed 1 targeting $attacker;", "  B activate $pinger ability printed 1 targeting A;\n A pass priority;\n B activate $pinger ability printed 1 targeting $attacker;\n A pass priority;\n B activate $pinger ability printed 1 targeting $attacker;");
    assert!(source.contains("\"+1/+1\": 10") && source.contains("targeting A;"));
    let (_, observed) = run(&source);
    assert!(observed.contains("A.life = 16;"), "{observed}");
    assert!(observed.contains("$attacker.damage = 4;"), "{observed}");
}

pub(crate) fn granting_counter_binding_survives_aura_departure() {
    // Player B casts Demystify in a later step, so B needs an untapped Plains.
    let source = COUNTER.replace("state {", "state { card \"Plains\" as $b_plains_1 { owner = B; controller = B; zone = battlefield; }")
        .replace("B activate $carrier ability printed 1 targeting $attacker;", "B activate $carrier ability printed 1 targeting $attacker hold;\n B cast \"Demystify\" as $remove targeting $archery;");
    assert!(source.contains("$b_plains_1") && source.contains("$remove"));
    let (_, observed) = run(&source);
    assert!(
        observed.contains("$archery.zone = A.graveyard;"),
        "{observed}"
    );
    assert!(observed.contains("$attacker.damage = 1;"), "{observed}");
}

pub(crate) fn cost_power_uses_departed_modified_power_for_every_creature() {
    let source = COST
        .replace("red: 4, colorless: 2", "red: 4, colorless: 2, green: 1")
        .replace(
            "state {",
            "state {\n  card \"Fortress Crab\" as $own_survivor { owner = A; zone = battlefield; }\n  card \"Fortress Crab\" as $other_survivor { owner = B; zone = battlefield; }",
        )
        .replace(
            "  A activate $infusion",
            "  A cast \"Giant Growth\" as $pump targeting $carrier;\n  A activate $infusion",
        );
    let (_, observed) = run(&source);
    assert!(observed.contains("$own_survivor.damage = 5;"), "{observed}");
    assert!(
        observed.contains("$other_survivor.damage = 5;"),
        "{observed}"
    );
    assert!(observed.contains("A.life = 20;"), "{observed}");
    assert!(observed.contains("B.life = 20;"), "{observed}");
    let source = COST
        .replace("red: 4, colorless: 2", "red: 4, colorless: 2, blue: 1")
        .replace(
            "  A activate $infusion",
            "  A cast \"Dizzy Spell\" as $shrink targeting $carrier;\n  A activate $infusion",
        );
    let (_, observed) = run(&source);
    assert!(
        observed.contains("$victim.zone = battlefield;"),
        "{observed}"
    );
    assert!(observed.contains("$victim.damage = 0;"), "{observed}");
}

#[test]
pub(crate) fn counter_grants_keep_independent_incarnations() {
    let (_, observed) = run(include_str!(
        "../../../compliance/cases/foundation/05-effects/granting-counter-independent-copies.mtg"
    ));
    assert!(
        observed.contains("$archery.counter[\"arrow\"] = 2;"),
        "{observed}"
    );
    assert!(
        observed.contains("$second.counter[\"arrow\"] = 5;"),
        "{observed}"
    );
    assert!(observed.contains("$attacker.damage = 7;"), "{observed}");
    assert!(observed.contains("$carrier.tapped = true;"), "{observed}");
}

#[test]
fn synthetic_counter_copy_source_remains_paired() {
    let name = "granting-counter-independent-copies-original.mtg";
    let native = crate::execute_source_with_path(
        COUNTER_COPIES_ORIGINAL.as_bytes(),
        name,
        crate::ExecutionPath::Native,
    );
    let recipient = crate::execute_source_with_path(
        COUNTER_COPIES_ORIGINAL.as_bytes(),
        name,
        crate::ExecutionPath::PlayerView,
    );
    for (boundary, result) in [("native", &native), ("PlayerView", &recipient)] {
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 0, "{boundary}: {output}");
        for expected in COUNTER_COPIES_ORIGINAL_CHECK
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                output.lines().any(|line| line == expected),
                "{boundary}: missing {expected}\n{output}"
            );
        }
    }
    assert_eq!(recipient.output, native.output);
}

pub(crate) fn nearby_cost_blocker_and_target_choices_are_rejected() {
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-cost-rejects-foreign-enchant.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-cost-rejects-unattached-sacrifice.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-power-threshold-rejects-blocker.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/granting-counter-rejects-idle-target.mtg"
        ),
    ] {
        let parsed = parse_input(source, "aura-negative.mtg").unwrap();
        let pack = compiler::get().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Illegal,
            "{:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| outcome.result()
                    != vizier_protocol::vizier::test::compliance::v1::ActionResult::Rejected)
        );
    }
}

pub(crate) fn shield_expires_and_static_grant_ends_with_aura() {
    let (_, observed) = run(include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-source-shield-expires.mtg"
    ));
    assert!(
        observed.contains("$attacker.zone = A.graveyard;"),
        "{observed}"
    );
    let (result, observed) = run(include_str!(
        "../../../compliance/cases/foundation/05-effects/attached-stat-damage-grant-ends.mtg"
    ));
    assert!(observed.contains("$bear.power = 2;"), "{observed}");
    let aliases = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    assert!(
        result
            .fixture
            .engine
            .effective_activated_ability_definition(aliases["bear"], 0)
            .is_none()
    );
}

pub(crate) fn protected_creature_departure_keeps_its_incarnation() {
    let source = WARD.replace(
        "state {",
        "state {\n  card \"Island\" as $a_island_1 { owner = A; controller = A; zone = battlefield; }",
    );
    assert_ne!(source, WARD);
    let source = format!(
        "{}actions {{\n A cast $armor targeting $attacker;\n A activate $armor ability printed 3 hold;\n A cast \"Unsummon\" as $bounce targeting $attacker;\n A choose for $armor choice 0 = $pinger;\n}}",
        source.split("actions {").next().unwrap()
    );
    let (_, observed) = run(&source);
    assert!(observed.contains("$attacker.zone = A.hand;"), "{observed}");
    assert!(
        observed.contains("$armor.zone = A.graveyard;"),
        "{observed}"
    );
}
