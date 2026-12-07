use crate::adapter::fixture_session;

fn assert_facts(output: &[u8], facts: &str) {
    let output = std::str::from_utf8(output).unwrap();
    for fact in facts.lines().filter(|line| !line.trim().is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

fn check_expiration(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
    source: &str,
    restored: &str,
) {
    // Reuse the exact catalog card and witnesses, casting during the end step.
    // The two empty-stack passes then cross cleanup into the next upkeep.
    let setup = source.split_once("actions {").unwrap().0;
    let setup = setup
        .replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        )
        .replace("mana A = { green: 1 };", "mana A = { blue: 1, green: 1 };");
    let expiring = format!(
        "{setup}actions {{\n  A cast $spell;\n  checkpoint;\n  A pass priority;\n  B pass priority;\n  assert_replay;\n}}\n"
    );
    let result = run(expiring.as_bytes(), "opponent-modifier-cleanup.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    assert_facts(&result.output, restored);
    assert_facts(
        &result.output,
        "turn.number = 3;\nturn.active_player = B;\nturn.step = upkeep;\n$spell.zone = A.graveyard;",
    );
}

macro_rules! expiration_case {
    ($test:ident, $path:literal, $restored:literal) => {
        fn $test(run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult) {
            check_expiration(
                run,
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../compliance/cases/sets/",
                    $path,
                    ".mtg"
                )),
                $restored,
            );
        }
    };
}

expiration_case!(
    cower_in_fear_expires_at_cleanup,
    "M13/cower-in-fear",
    "$small.zone = A.graveyard;\n$large.power = 2;\n$large.toughness = 2;\n$friendly.power = 2;\n$friendly.toughness = 2;"
);
expiration_case!(
    make_obsolete_expires_at_cleanup,
    "KLD/make-obsolete",
    "$small.zone = A.graveyard;\n$large.power = 2;\n$large.toughness = 2;\n$friendly.power = 2;\n$friendly.toughness = 2;"
);
expiration_case!(
    hysterical_blindness_expires_at_cleanup,
    "ISD/hysterical-blindness",
    "$small.power = 3;\n$small.toughness = 2;\n$large.power = 5;\n$large.toughness = 4;\n$friendly.power = 5;\n$friendly.toughness = 4;"
);
expiration_case!(
    hampering_snare_expires_at_cleanup,
    "IKO/hampering-snare",
    "$enemy.power = 3;\n$enemy.toughness = 2;\n$friendly.power = 3;\n$friendly.toughness = 2;\n$cycler.zone = A.hand;"
);
expiration_case!(
    suffocating_fumes_expires_at_cleanup,
    "IKO/suffocating-fumes",
    "$small.zone = A.graveyard;\n$large.power = 2;\n$large.toughness = 2;\n$friendly.power = 2;\n$friendly.toughness = 2;\n$cycler.zone = A.hand;"
);
expiration_case!(
    beyeen_veil_expires_at_cleanup,
    "ZNR/beyeen-veil-beyeen-coast",
    "$enemy.power = 3;\n$enemy.toughness = 2;\n$friendly.power = 3;\n$friendly.toughness = 2;"
);

fn beyeen_coast_enters_tapped_before_its_mana_ability(
    run: &mut impl FnMut(&[u8], &str) -> crate::AdapterResult,
) {
    let source = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets/ZNR/beyeen-veil-beyeen-coast.mtg"
    ));
    let entry = format!("{}}}\n", source.split_once("  A cast $untapper").unwrap().0);
    let result = run(entry.as_bytes(), "beyeen-coast-entry.mtg");
    assert_eq!(
        result.code,
        0,
        "{}",
        String::from_utf8_lossy(&result.output)
    );
    assert_facts(
        &result.output,
        "$entered.zone = battlefield;\n$entered.name = \"Beyeen Coast\";\n$entered.card_types = [\"Land\"];\n$entered.tapped = true;",
    );
}

// The packet extends the retained checkpoint/expiration evidence entry point.
pub(crate) fn assigned_toughness_modifiers_expire() {
    let mut run = fixture_session();
    cower_in_fear_expires_at_cleanup(&mut run);
    make_obsolete_expires_at_cleanup(&mut run);
    suffocating_fumes_expires_at_cleanup(&mut run);
}

pub(crate) fn assigned_power_modifiers_expire_and_coast_enters_tapped() {
    let mut run = fixture_session();
    hysterical_blindness_expires_at_cleanup(&mut run);
    hampering_snare_expires_at_cleanup(&mut run);
    beyeen_veil_expires_at_cleanup(&mut run);
    beyeen_coast_enters_tapped_before_its_mana_ability(&mut run);
}
