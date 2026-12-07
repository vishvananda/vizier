use crate::adapter::fixture_session;

const DIVIDED: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/chosen-divided-creature-damage.mtg"
);
const UNTAP: &str =
    include_str!("../../../compliance/cases/foundation/05-effects/chosen-x-target-land-untap.mtg");
const RETURN: &str = include_str!("testdata/upkeep-graveyard-source-return.mtg");

fn assert_result(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
    source: &str,
    code: u8,
) {
    let result = run(source.as_bytes(), "damage-activation.mtg");
    assert_eq!(
        result.code,
        code,
        "{}\n{source}",
        String::from_utf8_lossy(&result.output)
    );
}

#[test]
fn divided_damage_requires_positive_shares_and_exact_total() {
    let mut run = fixture_session();
    assert_result(&mut run, DIVIDED, 0);
    for (before, after) in [
        ("[4, 2]", "[4, 1]"),
        ("[4, 2]", "[4, 3]"),
        ("[4, 2]", "[6, 0]"),
        ("[4, 2]", "[4]"),
        ("[$first, $second]", "[$first, $first]"),
        ("[$first, $second]", "[$first, B]"),
        ("    divisions 1 = [4, 2];", ""),
    ] {
        assert_result(&mut run, &DIVIDED.replace(before, after), 1);
    }
    let empty = DIVIDED
        .replace("[$first, $second]", "[]")
        .replace("    divisions 1 = [4, 2];", "");
    assert_result(&mut run, &empty, 0);
}

pub(crate) fn chosen_x_untap_enforces_count_cost_type_and_source_readiness() {
    let mut run = fixture_session();
    assert_result(&mut run, UNTAP, 0);
    for (before, after) in [
        ("x = 2", "x = 1"),
        ("x = 2", "x = 3"),
        ("[$first, $second]", "[$first]"),
        ("[$first, $second]", "[$first, $first]"),
        ("[$first, $second]", "[$first, $nonland]"),
        (
            "controlled_since = before_current_turn;",
            "tapped = true; controlled_since = before_current_turn;",
        ),
    ] {
        assert_result(&mut run, &UNTAP.replace(before, after), 1);
    }
    let newly_cast = UNTAP
        .replace(
            "mana A = { colorless: 2 };",
            "mana A = { colorless: 2, green: 1 };",
        )
        .replace(
            "zone = battlefield; controlled_since = before_current_turn;",
            "zone = hand;",
        )
        .replace(
            "  A activate $source",
            "  A cast $source;\n  A activate $source",
        );
    assert_result(&mut run, &newly_cast, 1);
    let zero = UNTAP
        .replace("x = 2", "x = 0")
        .replace("[$first, $second]", "[]");
    assert_result(&mut run, &zero, 0);
}

pub(crate) fn graveyard_return_requires_own_upkeep_zone_and_payment() {
    let mut run = fixture_session();
    assert_result(&mut run, RETURN, 0);
    for (before, after) in [
        (
            "phase = beginning; step = upkeep;",
            "phase = precombat_main; step = none;",
        ),
        ("active = A;", "active = B;"),
        ("zone = graveyard", "zone = hand"),
        ("red: 3, colorless: 2", "red: 2, colorless: 3"),
        ("red: 3, colorless: 2", "red: 3, colorless: 1"),
        (
            "  A activate $source ability printed 1;",
            "  A activate $source ability printed 1;\n  A activate $source ability printed 1;",
        ),
    ] {
        let source = RETURN.replace(before, after).replace(
            "state {",
            "state {\n  priority { holder = A; started_with = A; passed = []; }",
        );
        assert_result(&mut run, &source, 1);
    }
}

pub(crate) fn hammer_return_then_cast_reaches_main_phase() {
    let source = include_str!("../../../compliance/cases/sets/MIR/hammer-of-bogardan.mtg");
    let mut run = fixture_session();
    let result = run(source.as_bytes(), "hammer.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
}

#[test]
fn chosen_x_divided_damage_checks_the_announced_variable() {
    let mut run = fixture_session();
    assert!(DIVIDED.contains("card \"Spreading Flames\" as $spell"));
    let source = DIVIDED
        .replace(
            "card \"Spreading Flames\" as $spell",
            "card \"Rolling Thunder\" as $spell",
        )
        .replace("red: 1, colorless: 6", "red: 2, colorless: 6")
        .replace("    target_group", "    variable x = 6;\n    target_group");
    assert_result(&mut run, &source, 0);
    assert_result(&mut run, &source.replace("[4, 2]", "[4, 1]"), 1);
    let zero = source
        .replace("x = 6", "x = 0")
        .replace("[$first, $second]", "[]")
        .replace("    divisions 1 = [4, 2];", "");
    assert_result(&mut run, &zero, 0);
}

#[test]
fn departed_target_does_not_transfer_its_damage_share() {
    let mut run = fixture_session();
    assert_result(
        &mut run,
        include_str!(
            "../../../compliance/cases/foundation/05-effects/chosen-divided-damage-target-departure.mtg"
        ),
        0,
    );
}

pub(crate) fn assert_damage_activation_regressions() {
    chosen_x_untap_enforces_count_cost_type_and_source_readiness();
    graveyard_return_requires_own_upkeep_zone_and_payment();
    hammer_return_then_cast_reaches_main_phase();
}
