//! Review of supported snow payments, source modifiers, activation limits,
//! sacrifice costs, ward and source-duration exile. No shared representation
//! changes. Native counterexamples supplement the canonical set cases;
//! `PlayerView` admission remains unverified on this pre-cutover base.

use crate::ExecutionPath;

// These mutation probes depend on the original synthetic spell and fodder definitions.
const THERMOPOD: &str = include_str!("testdata/thermopod-private-mutations.mtg");
const FROSTWALLA: &str = include_str!("../../../compliance/cases/sets/MH1/frostwalla.mtg");
const MOUTH: &str = include_str!("testdata/csp-mouth-of-ronom-original.mtg");
const SCREEN: &str = include_str!("../../../compliance/cases/sets/DSK/trapped-in-the-screen.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn replace_fixture_once(source: &str, original: &str, replacement: &str) -> String {
    assert_eq!(
        source.matches(original).count(),
        1,
        "fixture mutation anchor"
    );
    source.replacen(original, replacement, 1)
}

fn run_cases(cases: &[(String, u8, &[&str])]) {
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, (source, code, facts)) in cases.iter().enumerate() {
        let result = execute(source.as_bytes(), "snow-ward-review", ExecutionPath::Native);
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, *code, "case {index}: {output}");
        for fact in *facts {
            assert!(
                output.contains(fact),
                "case {index}: missing {fact}: {output}"
            );
        }
    }
}

pub(crate) fn frostwalla_pump_limit_is_per_object_and_snow_payment_is_required() {
    let activation = "A activate $walla ability printed 1;
                      A payment activate $snow_one; A payment commit;";
    run_cases(&[
        (
            with_actions(FROSTWALLA, activation),
            0,
            &[
                "$walla.power = 4;",
                "$walla.toughness = 4;",
                "$other.power = 2;",
            ],
        ),
        (
            with_actions(
                FROSTWALLA,
                &format!(
                    "{activation}
            A activate $walla ability printed 1;"
                ),
            ),
            1,
            &[],
        ),
        (
            with_actions(
                FROSTWALLA,
                &format!(
                    "{activation}
            A activate $other ability printed 1;
            A payment activate $snow_two; A payment commit;"
                ),
            ),
            0,
            &[
                "$walla.power = 4;",
                "$other.power = 4;",
                "$other.toughness = 4;",
            ],
        ),
        (
            with_actions(
                &FROSTWALLA.replace("Snow-Covered Forest", "Forest"),
                activation,
            ),
            1,
            &[],
        ),
        (
            with_actions(
                FROSTWALLA,
                &format!(
                    "{activation}
            A pass priority; B pass priority;"
                ),
            ),
            0,
            &[
                "$walla.power = 2;",
                "$walla.toughness = 2;",
                "turn.number = 3;",
            ],
        ),
    ]);
}

pub(crate) fn thermopod_haste_expires_and_sacrifice_includes_itself_but_not_opponents() {
    let cast = "A cast $thermopod; A pass priority; B pass priority;";
    let haste = "A activate $thermopod ability printed 1;
                 A payment activate $snow; A payment commit;";
    let ready = THERMOPOD
        .replace("zone = hand;", "zone = battlefield;")
        .replace("red: 1, colorless: 4", "red: 0, colorless: 0");
    let ending = ready.replace("phase = precombat_main; step = none;", "phase = ending; step = end;")
        .replace("state {", "state {\n  card \"Forest\" as $draw { owner = B; zone = B.library; }\n  card \"Snow-Covered Forest\" as $b_snow { owner = B; controller = B; zone = battlefield; }")
        .replace("definitions {", "definitions {\n  card @steal { name = \"Generic Haste Expiry Control\"; types = [instant]; oracle_text = \"Gain control of target creature.\"; }");
    run_cases(&[
        (
            with_actions(THERMOPOD, &format!("{cast} A attack [$thermopod] at B;")),
            1,
            &["illegal_attacker"],
        ),
        (
            with_actions(
                &THERMOPOD.replace("Snow-Covered Forest", "Forest"),
                &format!("{cast} {haste}"),
            ),
            1,
            &[],
        ),
        (
            with_actions(
                &ending,
                &format!(
                    "{haste}
            A pass priority; B pass priority;
            B cast @steal as $steal targeting $thermopod;
            B attack [$thermopod] at A;"
                ),
            ),
            1,
            &["illegal_attacker"],
        ),
        (
            with_actions(
                &ending,
                &format!(
                    "{haste}
            A pass priority; B pass priority;
            B cast @steal as $steal targeting $thermopod;
            B activate $thermopod ability printed 1;
            B payment activate $b_snow; B payment commit;
            B attack [$thermopod] at A;"
                ),
            ),
            0,
            &["A.life = 16;"],
        ),
        (
            with_actions(
                &ready,
                "A activate $thermopod ability printed 2 choosing { sacrifice = $fodder; };
            A activate $thermopod ability printed 2 choosing { sacrifice = $thermopod; };
            A cast @red_spell as $first; A cast @red_spell as $second;",
            ),
            0,
            &[
                "$thermopod.zone = A.graveyard;",
                "$fodder.zone = A.graveyard;",
                "$first.zone = A.graveyard;",
                "$second.zone = A.graveyard;",
            ],
        ),
        (
            with_actions(
                &ready.replace(
                    "card @fodder as $fodder { owner = A; controller = A;",
                    "card @fodder as $fodder { owner = B; controller = B;",
                ),
                "A activate $thermopod ability printed 2 choosing { sacrifice = $fodder; };",
            ),
            1,
            &[],
        ),
        (
            with_actions(
                &ready,
                "A activate $thermopod ability printed 2 choosing { sacrifice = $snow; };",
            ),
            1,
            &[],
        ),
    ]);
}

pub(crate) fn mouth_of_ronom_requires_snow_tap_sacrifice_and_a_creature_target() {
    let burn = "A activate $burn_mouth ability printed 2 targeting $target;
                A payment activate $forest_one; A payment activate $forest_two;
                A payment activate $forest_three; A payment activate $forest_four;
                A payment activate $snow; A payment commit;";
    run_cases(&[
        (with_actions(&MOUTH.replace("Snow-Covered Forest", "Forest"), burn), 1, &[]),
        (with_actions(&MOUTH.replace("as $burn_mouth { owner = A; controller = A; zone = battlefield;",
                                    "as $burn_mouth { owner = A; controller = A; zone = battlefield; tapped = true;"), burn), 1, &[]),
        (with_actions(&MOUTH.replace("types = [creature]; power = 2; toughness = 5;", "types = [artifact];"),
                      "A activate $burn_mouth ability printed 2 targeting $target;"),
         1, &["no_legal_targets"]),
        (with_actions(MOUTH, "A activate $burn_mouth ability printed 2 targeting B;"),
         1, &["illegal_target_decision"]),
        (with_actions(&MOUTH.replace("toughness = 5;", "toughness = 4;"), burn), 0,
         &["$burn_mouth.zone = A.graveyard;", "$target.zone = B.graveyard;"]),
    ]);
}

pub(crate) fn screen_target_domain_ward_payment_and_departure_are_exact() {
    let cast = "A cast $artifact_screen;
                A choose for $artifact_screen choice 0 = $artifact_victim;";
    run_cases(&[
        (
            with_actions(
                SCREEN,
                "A cast $warded_removal targeting $ward_subject;
            A payment auto; A pass priority; B pass priority;",
            ),
            0,
            &[
                "$ward_subject.zone = B.graveyard;",
                "$warded_removal.zone = A.graveyard;",
            ],
        ),
        (
            with_actions(
                &replace_fixture_once(
                    SCREEN,
                    "card \"Urza's Bauble\" as $artifact_victim { owner = B; controller = B;",
                    "card \"Urza's Bauble\" as $artifact_victim { owner = B; controller = A;",
                ),
                cast,
            ),
            1,
            &["chosen target is not eligible"],
        ),
        (
            with_actions(
                &replace_fixture_once(
                    SCREEN,
                    "card \"Urza's Bauble\" as $artifact_victim",
                    "card \"Tropical Island\" as $artifact_victim",
                ),
                cast,
            ),
            1,
            &["chosen target is not eligible"],
        ),
        (
            with_actions(
                &replace_fixture_once(
                    SCREEN,
                    "card \"Urza's Bauble\" as $artifact_victim",
                    "card \"Jace Beleren\" as $artifact_victim",
                ),
                cast,
            ),
            1,
            &["chosen target is not eligible"],
        ),
        (
            with_actions(
                SCREEN,
                &format!(
                    "{cast}
            A cast $own_removal targeting $artifact_screen hold;
            A pass priority; B pass priority;
            A pass priority; B pass priority;"
                ),
            ),
            0,
            &[
                "$artifact_screen.zone = A.graveyard;",
                "$artifact_victim.zone = battlefield;",
            ],
        ),
        (
            with_actions(
                &replace_fixture_once(
                    SCREEN,
                    "card \"Urza's Bauble\" as $artifact_victim { owner = B; controller = B;",
                    "card \"Urza's Bauble\" as $artifact_victim { owner = A; controller = B;",
                ),
                &format!(
                    "{cast} A pass priority; B pass priority;
                A cast $own_removal targeting $artifact_screen; A pass priority; B pass priority;"
                ),
            ),
            0,
            &[
                "$artifact_victim.zone = battlefield;",
                "$artifact_victim.controller = A;",
            ],
        ),
    ]);
}

pub(crate) fn sacrificed_floating_mana_replays_and_rebuilds_for_both_recipients() {
    use crate::player_view_sequence_tests::checkpoint;
    use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};
    const SOURCE: &str = include_str!(
        "../../../compliance/cases/foundation/04-mana/sacrificed-source-retains-floating-mana.mtg"
    );
    run_cases(&[(
        SOURCE.to_owned(),
        0,
        &[
            "$first.zone = A.graveyard;",
            "$second.zone = A.graveyard;",
            "$spell.zone = battlefield;",
            "$second_spell.zone = battlefield;",
            "$red_one.zone = A.graveyard;",
            "$red_two.zone = A.graveyard;",
            "stack.objects = [];",
        ],
    )]);
    crate::player_view_retained_cost_tests::compare_cases(&[(
        "foundation/04-mana/sacrificed-source-retains-floating-mana",
        0,
    )]);
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Thermopod",
        "Paradise Mantle",
        "Icehide Golem",
        "Shock",
    ])
    .unwrap();
    let parsed = crate::parse_input(SOURCE, "floating-mana.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    for prefix in 0..=input.actions.len() {
        let mut input = input.clone();
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        input.actions.truncate(prefix);
        let engine = if prefix == 0 {
            fixture.engine
        } else {
            let executed = crate::execute_fixture(fixture, &input).unwrap();
            assert_eq!(executed.report.category, crate::CaseCategory::Legal);
            assert!(executed.report.replay_checked);
            executed.fixture.engine
        };
        let restored = checkpoint(&engine);
        for recipient in engine.players() {
            let graph = engine.semantic_reference_graph(recipient).unwrap();
            let decoded = decode_reference_graph(
                &encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            // Repeated identical sources require an explicit bijection rather
            // than the unique-definition hypothesis used by sequence fixtures.
            let hypothesis = crate::player_view_retained_cost_tests::roots::truth(&engine, &graph);
            let root = vizier_magic::MagicEngine::from_semantic_graph(
                vizier_core::MatchId([247; 16]),
                [247; 32],
                engine.card_pack().clone(),
                &decoded,
                &hypothesis,
            )
            .unwrap_or_else(|error| panic!("prefix {prefix}, {recipient:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(recipient).unwrap(), graph);
            assert_eq!(restored.semantic_reference_graph(recipient).unwrap(), graph);
        }
    }
}
