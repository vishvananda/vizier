//! Existing set-keyword, second-spell, subtype-count and graveyard-cost owners.
//! No new representation or recipient mapping. Canonical cases cover the positive
//! compositions; these counterexamples cover timing, payment and target refusals.
//! Recipient admission remains unverified on the pre-cutover integration base.

const WITHER: &str = include_str!("../../../compliance/cases/sets/MH3/wither-and-bloom.mtg");
const NOMAD: &str = include_str!("../../../compliance/cases/sets/ECL/goldmeadow-nomad.mtg");

fn actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn run(cases: &[(String, u8, &[&str])]) {
    let sources = cases
        .iter()
        .map(|(s, _, _)| s.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, code, facts) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source.as_bytes(), "keyword-spell-packet", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, *code, "{path:?}: {source}\n{output}");
            for fact in *facts {
                assert!(
                    output.lines().any(|line| line == *fact),
                    "{path:?}: missing {fact}: {output}"
                );
            }
        }
    }
}

macro_rules! case {
    ($path:literal) => {{
        let source = include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"));
        let check = include_str!(concat!("../../../compliance/cases/sets/", $path, ".check"));
        (
            source.to_owned(),
            0,
            check
                .lines()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>(),
        )
    }};
}

pub(crate) fn keyword_and_count_compositions_agree_through_both_recipients() {
    let cases = [
        case!("EXO/skyshaper"),
        case!("ARB/dauntless-escort"),
        case!("ECL/boneclub-berserker"),
        case!("M13/blood-reckoning"),
    ];
    run(&cases
        .iter()
        .map(|(s, c, f)| (s.clone(), *c, f.as_slice()))
        .collect::<Vec<_>>());
}

pub(crate) fn second_spell_compositions_agree_through_both_recipients() {
    let cases = [case!("EOE/illvoi-operative"), case!("KHM/clarion-spirit")];
    run(&cases
        .iter()
        .map(|(s, c, f)| (s.clone(), *c, f.as_slice()))
        .collect::<Vec<_>>());
}

pub(crate) fn graveyard_compositions_agree_through_both_recipients() {
    let cases = [case!("ECL/goldmeadow-nomad"), case!("MH3/wither-and-bloom")];
    run(&cases
        .iter()
        .map(|(s, c, f)| (s.clone(), *c, f.as_slice()))
        .collect::<Vec<_>>());
}

pub(crate) fn graveyard_activations_require_sorcery_timing_payment_and_the_source() {
    let wither = WITHER
        .replace("zone = hand;", "zone = graveyard;")
        .replace("black: 4", "black: 2");
    for (source, activation, alias, pool) in [
        (
            wither.as_str(),
            "A activate $spell ability printed 2 targeting $ally;",
            "$spell",
            "black: 2",
        ),
        (
            NOMAD,
            "A activate $nomad ability printed 1;",
            "$nomad",
            "white: 1",
        ),
    ] {
        let opponent_turn = source.replace("state {", "state { turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = A; started_with = A; passed = []; }");
        let end_step = source.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
        let definition =
            "card @pending { name = \"Generic Pending Artifact\"; types = [artifact]; }";
        let pending = if source.contains("definitions {") {
            source.replace("definitions {", &format!("definitions {{ {definition}"))
        } else {
            source.replace(
                "state {",
                &format!("definitions {{ {definition} }} state {{"),
            )
        };
        let repeated = source.replace(
            pool,
            if alias == "$spell" {
                "black: 4"
            } else {
                "white: 2"
            },
        );
        let foreign = source.replace("state {", &format!("state {{ turn {{ number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; }} priority {{ holder = B; started_with = B; passed = []; }} mana B = {{ {pool} }};"));
        run(&[
            (actions(source, activation), 0, &["legal;"]),
            (actions(&opponent_turn, activation), 1, &[]),
            (actions(&end_step, activation), 1, &[]),
            (
                actions(
                    &pending,
                    &format!("A cast @pending as $pending hold; {activation}"),
                ),
                1,
                &[],
            ),
            (
                actions(&source.replace(pool, "colorless: 2"), activation),
                1,
                &[],
            ),
            (
                actions(
                    &source.replace("zone = graveyard;", "zone = hand;"),
                    activation,
                ),
                1,
                &[],
            ),
            (
                actions(&repeated, &format!("{activation} {activation}")),
                1,
                &[],
            ),
            (
                actions(
                    &foreign,
                    &format!(
                        "B activate {alias} ability printed {};",
                        if alias == "$spell" {
                            "2 targeting $victim"
                        } else {
                            "1"
                        }
                    ),
                ),
                1,
                &[],
            ),
        ]);
        if alias == "$nomad" {
            run(&[(
                actions(
                    &source.replace("zone = graveyard;", "zone = battlefield;"),
                    activation,
                ),
                1,
                &[],
            )]);
        }
    }
}

pub(crate) fn wither_target_control_and_temporary_stats_are_distinct() {
    run(&[
        (
            actions(
                WITHER,
                "A cast $spell targeting $victim; A activate $spell ability printed 2 targeting $victim;",
            ),
            1,
            &[],
        ),
        (actions(WITHER, "A cast $spell targeting A;"), 1, &[]),
        (
            actions(
                &WITHER.replace(
                    "state {",
                    "state { card \"Island\" as $draw { owner = B; zone = library; }",
                ),
                "A cast $spell targeting $victim; A activate $spell ability printed 2 targeting $ally; A attack [] at B; B attack [] at A;",
            ),
            0,
            &[
                "$victim.power = 5;",
                "$victim.toughness = 5;",
                "$ally.power = 6;",
                "$ally.toughness = 6;",
                "$spell.zone = exile;",
            ],
        ),
    ]);
}

pub(crate) fn sacrifice_precedes_resolution_and_subtype_counts_update_on_departure() {
    for (source, alias) in [
        (
            include_str!("../../../compliance/cases/sets/EXO/skyshaper.mtg"),
            "$skyshaper",
        ),
        (
            include_str!("../../../compliance/cases/sets/ARB/dauntless-escort.mtg"),
            "$escort",
        ),
    ] {
        let source_zone = format!("{alias}.zone = A.graveyard;");
        run(&[
            (
                actions(
                    source,
                    &format!("A activate {alias} ability printed 1 hold;"),
                ),
                0,
                &[&source_zone, "$friendly.zone = battlefield;"],
            ),
            (
                actions(
                    source,
                    &format!(
                        "A activate {alias} ability printed 1 hold; A activate {alias} ability printed 1;"
                    ),
                ),
                1,
                &[],
            ),
        ]);
    }
    let berserker = include_str!("../../../compliance/cases/sets/ECL/boneclub-berserker.mtg")
        .replace("state {", "state { mana A = { black: 2, colorless: 1 };");
    run(&[(
        actions(
            &berserker,
            "A cast \"Murder\" as $remove targeting $goblin2;",
        ),
        0,
        &[
            "$berserker.power = 4;",
            "$berserker.toughness = 4;",
            "$goblin2.zone = B.graveyard;",
            "$goblin1.power = 1;",
            "$human.power = 1;",
        ],
    )]);
}
