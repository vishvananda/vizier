//! Recipient impact: existing flying, hybrid/snow payment, source modifiers,
//! regeneration and bounded search shapes. The runtime repair belongs to
//! `vizier-magic::game::resolution_object_choice`: a paid sacrifice must not
//! suppress the later library decision. No representation or wire tag changes.
//! The eight canonical set cases and the positive/negative tests here exercise
//! initial state, payment, search suspension, departure, resolution and cleanup
//! through both adapters. Publication admission remains unverified without a
//! source-bound report from the unified integration checkout.
//! Shared regression IDs: `foundation.effects.sacrifice_cost_recruitment` and
//! `foundation.effects.sacrifice_cost_recruitment_declined`.

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const RIDER: &str = source!("SHM/rune-cervin-rider");
const TALON: &str = source!("EVE/talonrend");
const DIEFLYN: &str = source!("SHM/blistering-dieflyn");
const SPIRIT: &str = include_str!("testdata/suture-spirit-regeneration-review.mtg");
const GLIDER: &str = source!("PCY/bog-glider");
const MARSHAL: &str = source!("MMQ/ramosian-sky-marshal");
const FALCON: &str = source!("NEM/defiant-falcon");
const SHADE: &str = source!("CSP/chilling-shade");

type Case = (String, u8, Vec<String>);

fn example(source: impl Into<String>, code: u8, facts: &[&str]) -> Case {
    (
        source.into(),
        code,
        facts.iter().map(|s| (*s).to_owned()).collect(),
    )
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(cases: &[Case]) {
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, code, facts) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source.as_bytes(), "flying-activation-packet", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, *code, "{path:?}: {output}\n{source}");
            if *code == 1 {
                assert_ne!(output, "no_priority", "negative case must reach its rule");
            }
            for fact in facts {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}\n{output}"
                );
            }
        }
    }
}

#[test]
pub(crate) fn canonical_cards_agree_through_both_recipients() {
    macro_rules! paired {
        ($path:literal) => {{
            let check = include_str!(concat!("../../../compliance/cases/sets/", $path, ".check"));
            (
                source!($path).to_owned(),
                0,
                check
                    .lines()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            )
        }};
    }
    run(&[
        paired!("SHM/rune-cervin-rider"),
        paired!("EVE/talonrend"),
        paired!("SHM/blistering-dieflyn"),
        paired!("EVE/suture-spirit"),
        paired!("PCY/bog-glider"),
        paired!("MMQ/ramosian-sky-marshal"),
        paired!("NEM/defiant-falcon"),
        paired!("CSP/chilling-shade"),
    ]);
}

#[test]
pub(crate) fn sacrifice_cost_foundation_cases_agree_through_both_recipients() {
    macro_rules! paired {
        ($name:literal) => {{
            let source = include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".mtg"
            ));
            let check = include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".check"
            ));
            (
                source.to_owned(),
                0,
                check
                    .lines()
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
            )
        }};
    }
    let private = |source: &str, check: &str| {
        example(
            source,
            0,
            &check
                .lines()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>(),
        )
    };
    run(&[
        paired!("sacrifice-cost-recruitment"),
        paired!("sacrifice-cost-recruitment-declined"),
        private(
            include_str!("testdata/sacrifice-cost-recruitment-wizard-original.mtg"),
            include_str!("testdata/sacrifice-cost-recruitment-wizard-original.check"),
        ),
        private(
            include_str!("testdata/sacrifice-cost-recruitment-declined-wizard-original.mtg"),
            include_str!("testdata/sacrifice-cost-recruitment-declined-wizard-original.check"),
        ),
    ]);
}

pub(crate) fn pumps_accumulate_use_either_hybrid_color_and_expire() {
    let mut cases = Vec::new();
    for (source, alias, pool, colors, base, boosted) in [
        (
            RIDER,
            "rider",
            "green: 1, white: 1",
            ["green: 4", "white: 4"],
            (2, 2),
            (4, 4),
        ),
        (
            TALON,
            "talonrend",
            "red: 1",
            ["blue: 2", "red: 2"],
            (0, 5),
            (2, 3),
        ),
        (
            DIEFLYN,
            "dieflyn",
            "black: 1",
            ["black: 2", "red: 2"],
            (0, 1),
            (2, 1),
        ),
    ] {
        let activation = format!("A activate ${alias} ability printed 2;");
        for color in colors {
            let setup = source.replace(pool, color);
            cases.push(example(
                actions(&setup, &format!("{activation} {activation}")),
                0,
                &[
                    &format!("${alias}.power = {};", boosted.0),
                    &format!("${alias}.toughness = {};", boosted.1),
                ],
            ));
        }
        let ending = source.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
        cases.push(example(
            actions(
                &ending,
                &format!("{activation} A pass priority; B pass priority;"),
            ),
            0,
            &[
                "turn.number = 3;",
                &format!("${alias}.power = {};", base.0),
                &format!("${alias}.toughness = {};", base.1),
            ],
        ));
        cases.push(example(
            actions(&source.replace(pool, "colorless: 4"), &activation),
            1,
            &[],
        ));
        // No tap symbol: a newly controlled or already tapped creature can pump.
        let fresh_tapped =
            source.replace("controlled_since = before_current_turn;", "tapped = true;");
        cases.push(example(
            actions(&fresh_tapped, &activation),
            0,
            &["stack.objects = [];"],
        ));
    }
    run(&cases);
}

pub(crate) fn snow_payment_requires_a_snow_source_and_expires() {
    let mut cases = vec![
        example(SHADE.replace("Snow-Covered Swamp", "Swamp"), 1, &[]),
        example(
            actions(
                &SHADE.replace("Snow-Covered Swamp", "Snow-Covered Forest"),
                "A activate $shade ability printed 2;",
            ),
            0,
            &["$shade.power = 2;", "$shade.toughness = 2;"],
        ),
    ];
    let ending = SHADE.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    cases.push(example(
        actions(
            &ending,
            "A activate $shade ability printed 2; A pass priority; B pass priority;",
        ),
        0,
        &[
            "turn.number = 3;",
            "$shade.power = 1;",
            "$shade.toughness = 1;",
        ],
    ));
    let repeated = SHADE.replace("mana A =", "card \"Snow-Covered Forest\" as $second { owner = A; controller = A; zone = battlefield; } mana A =");
    cases.push(example(
        actions(
            &repeated,
            "A activate $shade ability printed 2; A activate $shade ability printed 2;",
        ),
        0,
        &[
            "$shade.power = 3;",
            "$shade.toughness = 3;",
            "$snow_source.tapped = true;",
            "$second.tapped = true;",
        ],
    ));
    run(&cases);
}

pub(crate) fn regeneration_targets_costs_and_one_shot_shields() {
    let mut cases = Vec::new();
    for pool in ["white: 3", "black: 3"] {
        cases.push(example(
            SPIRIT.replace("white: 1, black: 2", pool),
            0,
            &[
                "$victim.zone = battlefield;",
                "$victim.tapped = true;",
                "$victim.damage = 0;",
            ],
        ));
    }
    for pool in ["white: 2", "black: 2, red: 1", "colorless: 3"] {
        cases.push(example(SPIRIT.replace("white: 1, black: 2", pool), 1, &[]));
    }
    cases.push(example(
        actions(
            SPIRIT,
            "A activate $spirit ability printed 2 targeting $victim;",
        ),
        0,
        &["$victim.tapped = false;", "$victim.damage = 1;"],
    ));
    cases.push(example(actions(SPIRIT, "A activate $spirit ability printed 2 targeting $spirit; A cast @destroy as $destroy targeting $spirit;"), 0, &["$spirit.zone = battlefield;", "$spirit.tapped = true;"]));
    cases.push(example(
        SPIRIT.replace("card \"Runeclaw Bear\"", "card \"Swamp\""),
        1,
        &[],
    ));
    cases.push(example(
        SPIRIT.replace(
            "card \"Runeclaw Bear\" as $victim {\n    owner = A; controller = A;",
            "card \"Runeclaw Bear\" as $victim {\n    owner = B; controller = B;",
        ),
        0,
        &["$victim.zone = battlefield;", "$victim.tapped = true;"],
    ));
    cases.push(example(actions(SPIRIT, "A activate $spirit ability printed 2 targeting $victim; A cast @destroy as $first targeting $victim; A cast @destroy as $second targeting $victim;"), 0, &["$victim.zone = A.graveyard;"]));
    let ending = SPIRIT.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    cases.push(example(actions(&ending, "A activate $spirit ability printed 2 targeting $victim; A pass priority; B pass priority; B cast @destroy as $destroy targeting $victim;"), 0, &["$victim.zone = A.graveyard;"]));
    run(&cases);
}

pub(crate) fn every_assigned_flyer_rejects_a_ground_blocker_and_blocks_a_flyer() {
    let mut cases = Vec::new();
    for (source, alias) in [
        (RIDER, "rider"),
        (TALON, "talonrend"),
        (DIEFLYN, "dieflyn"),
        (SPIRIT, "spirit"),
        (GLIDER, "glider"),
        (MARSHAL, "marshal"),
        (FALCON, "falcon"),
        (SHADE, "shade"),
    ] {
        let header = source
            .split("definitions {")
            .next()
            .unwrap()
            .split("state {")
            .next()
            .unwrap();
        let (name, _) = source.split_once(&format!("\" as ${alias}")).unwrap();
        let name = name.rsplit_once("card \"").unwrap().1;
        let input = format!(
            r#"{header}
            definitions {{
              card @ground {{ name = "Generic Ground Blocker"; types = [creature]; power = 0; toughness = 10; }}
              card @air {{ name = "Generic Flying Attacker"; types = [creature]; power = 0; toughness = 10; abilities {{ keyword flying; }} }}
            }}
            state {{
              card "{name}" as $subject {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}
              card @ground as $ground {{ owner = B; controller = B; zone = battlefield; }}
              card @air as $air {{ owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }}
            }}
            actions {{ A attack [$subject] at B hold; B block [$ground -> $subject]; }}"#
        );
        cases.push(example(&input, 1, &[]));
        let defense = input.replace("state {", "state { turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = B; started_with = B; passed = []; }");
        cases.push(example(
            actions(
                &defense,
                "B attack [$air] at A hold; A block [$subject -> $air];",
            ),
            0,
            &["A.life = 20;", "$subject.zone = battlefield;"],
        ));
    }
    run(&cases);
}

fn recruitment_cases(
    source: &str,
    alias: &str,
    target: &str,
    subtype: &str,
    limit: u32,
    pool: Option<&str>,
    rejection: (u8, &str),
) {
    // The Rust mutations change the recruit's type and mana value independently.
    let library_entry = format!(" as ${target} {{ owner = A; zone = library; }}");
    let printed_recruit = source
        .lines()
        .find(|line| line.trim_start().starts_with("card \"") && line.ends_with(&library_entry))
        .expect("printed recruit in the player's library");
    let source = source
        .replace(printed_recruit, &format!("  card @recruit{library_entry}"))
        .replace(
            "state {",
            &format!(
                "definitions {{ card @recruit {{ name = \"Recruitment Probe\"; types = [creature]; subtypes = [{subtype}]; mana_cost = [generic {limit}]; power = 1; toughness = 1; }} }}\nstate {{"
            ),
        );
    let mut cases = Vec::new();
    for changed in [
        source.replace(
            &format!("generic {limit}"),
            &format!("generic {}", limit + 1),
        ),
        source.replace(&format!("subtypes = [{subtype}]"), "subtypes = [wizard]"),
        source.replace("types = [creature]", "types = [instant]"),
        source.replace(
            &format!("as ${target} {{ owner = A; zone = library; }}"),
            &format!("as ${target} {{ owner = B; zone = library; }}"),
        ),
    ] {
        let changed = changed.replace("definitions {", &format!("definitions {{ card @valid {{ name = \"Generic Eligible Recruit\"; types = [artifact]; subtypes = [{subtype}]; }}"))
                .replace("state {", "state { card @valid as $valid { owner = A; zone = library; }");
        // Keep the decision open with an eligible control. The object
        // search and group choice protocols report different rejections.
        cases.push(example(changed, rejection.0, &[rejection.1]));
    }
    let artifact = source.replace("types = [creature]", "types = [artifact]");
    cases.push(example(
        artifact,
        0,
        &[&format!("${target}.zone = battlefield;")],
    ));
    cases.push(example(
        source.replace(&format!("choice 0 = ${target}"), "choice 0 = []"),
        0,
        &[
            &format!("${target}.zone = A.library;"),
            &format!("${alias}.tapped = true;"),
        ],
    ));
    for changed in [
        {
            let fresh = source
                .replacen("zone = battlefield;", "zone = A.hand;", 1)
                .replace("controlled_since = before_current_turn;", "");
            let fresh = if let Some(pool) = pool {
                fresh.replace(pool, "colorless: 20, white: 3, black: 3")
            } else {
                fresh.replace("state {", "state { mana A = { colorless: 20, black: 3 };")
            };
            fresh.replace("actions {", &format!("actions {{ A cast ${alias};"))
        },
        source.replace(
            "controlled_since = before_current_turn;",
            "controlled_since = before_current_turn; tapped = true;",
        ),
    ] {
        cases.push(example(changed, 1, &[]));
    }
    if let Some(pool) = pool {
        cases.push(example(source.replace(pool, "colorless: 0"), 1, &[]));
    }
    run(&cases);
}

#[test]
fn marshal_recruitment_bounds_permanent_types_optional_choices_and_costs() {
    recruitment_cases(
        MARSHAL,
        "marshal",
        "rebel",
        "rebel",
        6,
        Some("colorless: 7"),
        (1, "chosen object is not eligible"),
    );
}

#[test]
fn falcon_recruitment_bounds_permanent_types_optional_choices_and_costs() {
    recruitment_cases(
        FALCON,
        "falcon",
        "rebel",
        "rebel",
        3,
        Some("colorless: 4"),
        (1, "chosen object is not eligible"),
    );
}

#[test]
fn glider_recruitment_bounds_permanent_types_optional_choices_and_costs() {
    recruitment_cases(
        GLIDER,
        "glider",
        "mercenary",
        "mercenary",
        2,
        None,
        (1, "object-group answer is outside the pending choice"),
    );
    // The sacrificed object must be our land, and payment is not a search pick.
    run(&[
        example(
            GLIDER.replace("card \"Swamp\" as $land", "card \"Runeclaw Bear\" as $land"),
            1,
            &[],
        ),
        example(
            GLIDER.replace(
                "as $land { owner = A; controller = A;",
                "as $land { owner = B; controller = B;",
            ),
            1,
            &[],
        ),
    ]);
}
