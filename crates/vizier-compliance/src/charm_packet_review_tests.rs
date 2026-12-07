//! Existing modal, target, continuous-effect and choice shapes only.
//! Owners: the shared mode/selection IR, Magic combat and continuous effects,
//! and the shared zone-move and discard continuation procedures. Each test
//! exercises the canonical set case and counterexamples through both recipients,
//! including view round trips and independent roots in the compliance adapter.
//! These local recipient checks do not claim unified integration admission.

use crate::ExecutionPath;

const HOPE: (&str, &str) = (
    include_str!("testdata/hope-charm-probe.mtg"),
    include_str!("testdata/hope-charm-probe.check"),
);
const FEVER: (&str, &str) = (
    include_str!("testdata/fever-charm-probe.mtg"),
    include_str!("testdata/fever-charm-probe.check"),
);
const PIRACY: (&str, &str) = (
    include_str!("testdata/piracy-charm-probe.mtg"),
    include_str!("testdata/piracy-charm-probe.check"),
);
const RESOLVE: (&str, &str) = (
    include_str!("testdata/sarkhan-s-resolve-probe.mtg"),
    include_str!("testdata/sarkhan-s-resolve-probe.check"),
);
const UMEZAWA: (&str, &str) = (
    include_str!("testdata/umezawa-s-charm-probe.mtg"),
    include_str!("testdata/umezawa-s-charm-probe.check"),
);
const ALLEY: (&str, &str) = (
    include_str!("testdata/alley-evasion-probe.mtg"),
    include_str!("testdata/alley-evasion-probe.check"),
);
const FUNERAL: (&str, &str) = (
    include_str!("testdata/funeral-charm-probe.mtg"),
    include_str!("testdata/funeral-charm-probe.check"),
);
const DROMAR: (&str, &str) = (
    include_str!("testdata/dromar-s-charm-probe.mtg"),
    include_str!("testdata/dromar-s-charm-probe.check"),
);

struct Scenario {
    source: String,
    code: u8,
    facts: String,
}

fn scenario(source: &str, actions: &str, code: u8, facts: &str) -> Scenario {
    let header = source.split_once("actions {").unwrap().0;
    Scenario {
        source: format!("{header}actions {{ {actions} }}"),
        code,
        facts: facts.to_owned(),
    }
}

fn run(canonical: (&str, &str), mut cases: Vec<Scenario>) {
    cases.push(Scenario {
        source: canonical.0.to_owned(),
        code: 0,
        facts: canonical.1.to_owned(),
    });
    let sources = cases
        .iter()
        .map(|case| case.source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for case in cases {
        let mut native = None;
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(case.source.as_bytes(), "charm-review", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(
                result.code, case.code,
                "{path:?}: {output}\n{}",
                case.source
            );
            for fact in case.facts.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
            if case.code == 0 {
                if let Some(expected) = &native {
                    assert_eq!(&result.output, expected, "recipient observation differs");
                } else {
                    native = Some(result.output);
                }
            }
        }
    }
}

fn expired(source: &str, actions: &str, facts: &str) -> Scenario {
    let source = source.replace(
        "state {",
        "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }
         card \"Island\" as $draw { owner = B; zone = library; }",
    );
    scenario(
        &source,
        &format!("{actions} A pass priority; B pass priority;"),
        0,
        facts,
    )
}

fn cardinality(source: &str, spell: &str, targets: &str) -> Vec<Scenario> {
    ["", "mode 1, mode 2", "mode 1, mode 1"]
        .map(|modes| {
            scenario(
                source,
                &format!("A cast ${spell} choosing {{ mode_group 1 = [{modes}]; {targets} }};"),
                1,
                "",
            )
        })
        .into()
}

pub(crate) fn hope_modes_target_domains_and_first_strike_duration() {
    let mut cases = cardinality(
        HOPE.0,
        "first_strike_charm",
        "target_group 1 = [$attacker]; target_group 2 = [B];",
    );
    cases.push(scenario(
        HOPE.0,
        "A cast $aura_charm choosing { mode_group 1 = [mode 3]; target_group 1 = [$attacker]; };",
        1,
        "",
    ));
    let plain = HOPE.0.replacen(
        "state {",
        "state { card \"Gaea's Anthem\" as $plain { owner = B; zone = battlefield; }",
        1,
    );
    cases.push(scenario(
        &plain,
        "A cast $aura_charm choosing { mode_group 1 = [mode 3]; target_group 1 = [$plain]; };",
        1,
        "",
    ));
    cases.push(scenario(
        HOPE.0,
        "A cast $life_charm choosing { mode_group 1 = [mode 2]; target_group 1 = [A]; };",
        0,
        "A.life = 22;\nB.life = 20;",
    ));
    keyword_duration(
        &mut cases,
        HOPE.0,
        "first_strike",
        "first_strike_charm",
        1,
        "attacker",
    );
    run(HOPE, cases);
}

// A keyword-selective probe distinguishes a temporary grant from an intrinsic
// keyword. The assigned spell is always the real Oracle-parsed catalog card.
fn keyword_duration(
    cases: &mut Vec<Scenario>,
    source: &str,
    keyword: &str,
    spell: &str,
    mode: u8,
    target: &str,
) {
    let probe = format!(
        "card @probe {{ name = \"Generic Keyword Probe\"; types = [instant]; abilities {{ spell deal_damage_each 1 creature without_keyword {keyword} and_players; }} }}"
    );
    let source = if source.contains("definitions {") {
        source.replacen("definitions {", &format!("definitions {{\n{probe}"), 1)
    } else {
        source.replacen(
            "state {",
            &format!("definitions {{\n{probe}\n}}\nstate {{"),
            1,
        )
    };
    let cast = format!(
        "A cast ${spell} choosing {{ mode_group 1 = [mode {mode}]; target_group 1 = [${target}]; }};"
    );
    cases.push(scenario(
        &source,
        &format!("{cast} A cast @probe as $probe;"),
        0,
        &format!("${target}.damage = 0;"),
    ));
    let mut expiry = expired(&source, &cast, &format!("${target}.damage = 1;"));
    expiry.source = expiry.source.replace(
        "B pass priority;",
        "B pass priority; B cast @probe as $probe;",
    );
    cases.push(expiry);
}

pub(crate) fn fever_haste_power_damage_and_wizard_restriction() {
    let mut cases = cardinality(
        FEVER.0,
        "haste_mode",
        "target_group 1 = [$haste_creature]; target_group 2 = [$power_creature];",
    );
    cases.push(scenario(
        FEVER.0,
        "A cast $wizard_mode choosing { mode_group 1 = [mode 3]; target_group 1 = [$blocker]; };",
        1,
        "",
    ));
    // Keep the exact noncreature Wizard hypothetical for this type-boundary probe.
    let noncreature = include_str!("testdata/ons-fever-charm-original.mtg")
        .replace(
            "types = [creature]; subtypes = [wizard]",
            "types = [artifact]; subtypes = [wizard]",
        )
        .replace("power = 1; toughness = 4;", "");
    cases.push(scenario(
        &noncreature,
        "A cast $wizard_mode choosing { mode_group 1 = [mode 3]; target_group 1 = [$wizard]; };",
        1,
        "",
    ));
    cases.push(expired(FEVER.0, "A cast $power_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$power_creature]; };", "$power_creature.power = 2;\n$power_creature.toughness = 2;"));
    keyword_duration(
        &mut cases,
        FEVER.0,
        "haste",
        "haste_mode",
        1,
        "haste_creature",
    );
    run(FEVER, cases);
}

fn landwalk_cases(
    canonical: (&str, &str),
    spell: &str,
    walk_mode: u8,
    land: &str,
) -> Vec<Scenario> {
    let source = canonical.0.replace(
        "state {",
        "state { card \"Balduvian Bears\" as $blocker { owner = B; controller = B; zone = battlefield; }",
    );
    let actions = format!(
        "A cast ${spell} choosing {{ mode_group 1 = [mode {walk_mode}]; target_group 1 = [$walker]; }}; A attack [$walker] at B hold; B block [$blocker -> $walker];"
    );
    let mut cases = vec![scenario(&source, &actions, 1, "")];
    // The attack must remain blockable when only the attacker's controller
    // controls the named land, even while the grant is active.
    let no_land = source.replace(
        &format!("as ${land} {{ owner = B; controller = B;"),
        &format!("as ${land} {{ owner = A; controller = A;"),
    );
    cases.push(scenario(
        &no_land,
        &actions,
        0,
        "$walker.zone = A.graveyard;\n$blocker.zone = B.graveyard;",
    ));
    keyword_duration(
        &mut cases,
        canonical.0,
        if land == "island" {
            "islandwalk"
        } else {
            "swampwalk"
        },
        spell,
        walk_mode,
        "walker",
    );
    cases
}

pub(crate) fn piracy_landwalk_discard_choice_and_stat_expiration() {
    let mut cases = landwalk_cases(PIRACY, "walk_mode", 1, "island");
    discard_cases(&mut cases, PIRACY.0, 3);
    cases.push(expired(
        PIRACY.0,
        "A cast $change_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$changed]; };",
        "$changed.power = 2;\n$changed.toughness = 2;",
    ));
    run(PIRACY, cases);
}

pub(crate) fn funeral_landwalk_discard_choice_and_stat_expiration() {
    let mut cases = landwalk_cases(FUNERAL, "walk_mode", 3, "swamp");
    discard_cases(&mut cases, FUNERAL.0, 1);
    cases.push(expired(
        FUNERAL.0,
        "A cast $change_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$changed]; };",
        "$changed.power = 2;\n$changed.toughness = 2;",
    ));
    run(FUNERAL, cases);
}

fn discard_cases(cases: &mut Vec<Scenario>, source: &str, mode: u8) {
    let cast = format!(
        "A cast $discard_mode choosing {{ mode_group 1 = [mode {mode}]; target_group 1 = [B]; }};"
    );
    cases.push(scenario(
        source,
        &format!("{cast} B choose for $discard_mode choice 0 = $retained;"),
        0,
        "$retained.zone = B.graveyard;\n$discarded.zone = B.hand;",
    ));
    cases.push(scenario(
        source,
        &format!("{cast} A choose for $discard_mode choice 0 = $discarded;"),
        1,
        "",
    ));
    let empty = source.replace("zone = hand;", "zone = library;").replace(
        "as $discard_mode { owner = A; zone = library;",
        "as $discard_mode { owner = A; zone = hand;",
    );
    cases.push(scenario(&empty, &cast, 0, "stack.objects = [];"));
    cases.push(scenario(source, &format!("A cast $discard_mode choosing {{ mode_group 1 = [mode {mode}]; target_group 1 = [A]; }}; A choose for $discard_mode choice 0 = $change_mode;"), 0, "$change_mode.zone = A.graveyard;\n$discarded.zone = B.hand;"));
}

pub(crate) fn resolve_flying_restriction_and_pump_duration() {
    let mut cases = cardinality(
        RESOLVE.0,
        "pump_mode",
        "target_group 1 = [$subject]; target_group 2 = [$flyer];",
    );
    cases.push(scenario(
        RESOLVE.0,
        "A cast $destroy_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$subject]; };",
        1,
        "",
    ));
    cases.push(expired(
        RESOLVE.0,
        "A cast $pump_mode choosing { mode_group 1 = [mode 1]; target_group 1 = [$subject]; };",
        "$subject.power = 2;\n$subject.toughness = 3;",
    ));
    run(RESOLVE, cases);
}

pub(crate) fn umezawa_targetless_life_and_both_stat_durations() {
    let mut cases = cardinality(
        UMEZAWA.0,
        "positive_mode",
        "target_group 1 = [$positive]; target_group 2 = [$negative];",
    );
    cases.push(expired(UMEZAWA.0, "A cast $positive_mode choosing { mode_group 1 = [mode 1]; target_group 1 = [$positive]; }; A cast $negative_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$negative]; };", "$positive.power = 2;\n$positive.toughness = 2;\n$negative.power = 2;\n$negative.toughness = 2;"));
    let original_target = "card \"Balduvian Bears\" as $negative";
    assert!(
        UMEZAWA.0.contains(original_target),
        "printed negative-target anchor"
    );
    let lethal = UMEZAWA
        .0
        .replace(original_target, "card \"Dwarven Trader\" as $negative");
    assert_ne!(lethal, UMEZAWA.0);
    cases.push(scenario(&lethal, "A cast $negative_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$negative]; };", 0, "$negative.zone = B.graveyard;"));
    run(UMEZAWA, cases);
}

pub(crate) fn alley_controller_restrictions_owner_hand_and_duration() {
    let mut cases = cardinality(
        ALLEY.0,
        "boost_mode",
        "target_group 1 = [$boosted]; target_group 2 = [$returned];",
    );
    let foreign = ALLEY.0.replace(
        "as $boosted { owner = A; controller = A;",
        "as $boosted { owner = A; controller = B;",
    );
    for mode in [1, 2] {
        cases.push(scenario(&foreign, &format!("A cast $boost_mode choosing {{ mode_group 1 = [mode {mode}]; target_group 1 = [$boosted]; }};"), 1, ""));
    }
    cases.push(expired(
        ALLEY.0,
        "A cast $boost_mode choosing { mode_group 1 = [mode 1]; target_group 1 = [$boosted]; };",
        "$boosted.power = 2;\n$boosted.toughness = 2;",
    ));
    run(ALLEY, cases);
}

pub(crate) fn dromar_targetless_life_counter_and_shrink_duration() {
    let mut cases = cardinality(DROMAR.0, "life_mode", "");
    cases.push(scenario(
        DROMAR.0,
        "A cast $counter_mode choosing { mode_group 1 = [mode 2]; target_group 1 = [$subject]; };",
        1,
        "",
    ));
    cases.push(expired(
        DROMAR.0,
        "A cast $shrink_mode choosing { mode_group 1 = [mode 3]; target_group 1 = [$subject]; };",
        "$subject.power = 3;\n$subject.toughness = 3;",
    ));
    run(DROMAR, cases);
}
