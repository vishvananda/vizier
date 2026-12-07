//! Canonical packet proofs include issued recipient actions and payment boundaries.
use crate::{CaseCategory, CasePackCompiler, ExecutionPath};
use std::sync::OnceLock;

const SARKHAN: &str = include_str!("testdata/sarkhan-vol-probe.mtg");
const FRIGATE: &str = include_str!("testdata/lumen-class-frigate-probe.mtg");
const SONG: &str =
    include_str!("../../../compliance/cases/sets/ZNR/song-mad-treachery-song-mad-ruins.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: OnceLock<CasePackCompiler> = OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Kitchen Finks",
            "Song-Mad Treachery // Song-Mad Ruins",
            "Prodigal Sorcerer",
            "Twiddle",
            "Trapjaw Kelpie",
            "Kithkin Spellduster",
            "Gaea's Anthem",
            "Aven Envoy",
            "Sarkhan Vol",
            "Elvish Warrior",
            "Scuzzback Marauders",
            "Rendclaw Trow",
            "Lumen-Class Frigate",
            "Dwarven Trader",
            "Dune Beetle",
            "Forest",
            "Mountain",
            "Plains",
            "Island",
            "Swamp",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory, facts: &str) -> usize {
    let parsed = crate::parse_input(source, "persist-station-packet-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    let mut created_tokens = 0;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = match crate::execute_fixture_with_path(
            crate::build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        ) {
            Ok(result) => result,
            Err(error) => {
                assert_eq!(expected, CaseCategory::Illegal, "{path:?}: {error}");
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "{path:?}: {error}"
                );
                continue;
            }
        };
        assert_eq!(
            result.report.category, expected,
            "{path:?}: {:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), input.actions.len());
        let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
        assert!(
            result.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                        | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
                ))
        );
        if expected == CaseCategory::Legal {
            assert!(result.report.replay_checked);
        }
        let output =
            crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
        for fact in facts
            .lines()
            .filter(|fact| !fact.is_empty() && *fact != "legal;")
        {
            assert!(
                output.lines().any(|line| line == fact),
                "{path:?}: missing {fact}\n{output}"
            );
        }
        created_tokens = output
            .lines()
            .filter(|line| {
                line.starts_with("$created_token_") && line.ends_with(".zone = battlefield;")
            })
            .count();
        observations.push(output);
    }
    if expected == CaseCategory::Legal {
        assert_eq!(observations[0], observations[1]);
    }
    created_tokens
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

pub(crate) fn kitchen_finks_and_trapjaw_kelpie_agree_through_both_recipients() {
    for (source, check) in [
        (
            include_str!("../../../compliance/cases/sets/SHM/kitchen-finks.mtg"),
            include_str!("../../../compliance/cases/sets/SHM/kitchen-finks.check"),
        ),
        (
            include_str!("../../../compliance/cases/sets/EVE/trapjaw-kelpie.mtg"),
            include_str!("../../../compliance/cases/sets/EVE/trapjaw-kelpie.check"),
        ),
    ] {
        run(source, CaseCategory::Legal, check);
    }
}

pub(crate) fn spellduster_and_marauders_agree_through_both_recipients() {
    for (source, check) in [
        (
            include_str!("../../../compliance/cases/sets/EVE/kithkin-spellduster.mtg"),
            include_str!("../../../compliance/cases/sets/EVE/kithkin-spellduster.check"),
        ),
        (
            include_str!("../../../compliance/cases/sets/SHM/scuzzback-marauders.mtg"),
            include_str!("../../../compliance/cases/sets/SHM/scuzzback-marauders.check"),
        ),
    ] {
        run(source, CaseCategory::Legal, check);
    }
}

pub(crate) fn rendclaw_trow_agrees_through_both_recipients() {
    run(
        include_str!("../../../compliance/cases/sets/EVE/rendclaw-trow.mtg"),
        CaseCategory::Legal,
        include_str!("../../../compliance/cases/sets/EVE/rendclaw-trow.check"),
    );
}

pub(crate) fn frigate_agrees_through_both_recipients() {
    run(
        FRIGATE,
        CaseCategory::Legal,
        include_str!("testdata/lumen-class-frigate-probe.check"),
    );
}

pub(crate) fn sarkhan_and_song_mad_expire_through_both_recipients() {
    for (source, check, token_count) in [
        (SARKHAN, include_str!("testdata/sarkhan-vol-probe.check"), 5),
        (
            SONG,
            include_str!(
                "../../../compliance/cases/sets/ZNR/song-mad-treachery-song-mad-ruins.check"
            ),
            0,
        ),
    ] {
        assert_eq!(run(source, CaseCategory::Legal, check), token_count);
    }
}

pub(crate) fn frigate_thresholds_are_exact() {
    let activation = "A activate $ship ability printed 1 choosing { sacrifice = $pilot_one; };";
    run(
        &actions(FRIGATE, "A pass priority;"),
        CaseCategory::Legal,
        "$ship.card_types = [\"Artifact\"];\n$pilot_one.power = 6;",
    );
    run(
        &actions(FRIGATE, activation),
        CaseCategory::Legal,
        "$ship.card_types = [\"Artifact\"];\n$ship.counter[\"charge\"] = 6;\n$pilot_two.power = 7;",
    );
    let first = "card \"Cowl Prowler\" as $pilot_one";
    let second = "card \"Kindercatch\" as $pilot_two";
    assert!(
        FRIGATE.contains(first) && FRIGATE.contains(second),
        "printed pilot anchors"
    );
    let low = FRIGATE
        .replace(first, "card \"Dwarven Trader\" as $pilot_one")
        .replace(second, "card \"Dwarven Trader\" as $pilot_two");
    run(
        &actions(&low, activation),
        CaseCategory::Legal,
        "$ship.card_types = [\"Artifact\"];\n$ship.counter[\"charge\"] = 1;\n$pilot_two.power = 1;",
    );
}

#[test]
fn station_striation_grants_artifacts_mana_only_at_threshold() {
    run(
        include_str!("testdata/station-granted-artifact-mana.mtg"),
        CaseCategory::Legal,
        include_str!("testdata/station-granted-artifact-mana.check"),
    );
    let unavailable = include_str!("testdata/station-granted-artifact-mana-unavailable.mtg");
    run(
        &actions(
            unavailable,
            "A activate $ship ability printed 1 choosing { sacrifice = $pilot; };",
        ),
        CaseCategory::Legal,
        "$ship.counter[\"charge\"] = 1;\n$pilot.tapped = true;",
    );
    run(unavailable, CaseCategory::Illegal, "");
}

pub(crate) fn frigate_station_cost_restrictions_are_exact() {
    let activation = "A activate $ship ability printed 1 choosing { sacrifice = $pilot_one; };";
    run(
        &actions(FRIGATE, &format!("{activation} {activation}")),
        CaseCategory::Illegal,
        "",
    );
    run(
        &actions(FRIGATE, &activation.replace("$pilot_one", "$flyer")),
        CaseCategory::Illegal,
        "",
    );
    let activated = format!(
        "{activation} A activate $ship ability printed 1 choosing {{ sacrifice = $pilot_two; }};"
    );
    run(
        &actions(
            FRIGATE,
            &format!(
                "{activated} A activate $ship ability printed 1 choosing {{ sacrifice = $ship; }};"
            ),
        ),
        CaseCategory::Illegal,
        "",
    );
    let flyer = "card \"Dawn Gryff\" as $flyer";
    assert!(FRIGATE.contains(flyer), "printed flyer anchor");
    let ground_blocker = FRIGATE.replace(flyer, "card \"Dwarven Trader\" as $flyer");
    run(
        &actions(
            &ground_blocker,
            &format!("{activated} A attack [$ship] at B hold;"),
        ),
        CaseCategory::Legal,
        "$ship.counter[\"charge\"] = 13;\n$flyer.power = 1;",
    );
    run(
        &actions(
            &ground_blocker,
            &format!("{activated} A attack [$ship] at B hold; B block [$flyer -> $ship];"),
        ),
        CaseCategory::Illegal,
        "",
    );
    let end_step = FRIGATE.replace("state {", "state { turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }");
    run(&actions(&end_step, activation), CaseCategory::Illegal, "");
}

pub(crate) fn sarkhan_pump_captures_only_current_friendly_creatures_and_shares_loyalty_limit() {
    run(
        &actions(
            SARKHAN,
            "A activate $sarkhan ability printed 1; A attack [$friendly] at B; A pass priority; B pass priority; A pass priority; B pass priority; B cast @haste_probe as $probe;",
        ),
        CaseCategory::Legal,
        "$friendly.power = 2;\n$friendly.toughness = 3;\n$friendly.damage = 0;\nA.life = 19;\nB.life = 16;",
    );
    run(
        &actions(SARKHAN, "A activate $sarkhan ability printed 1;"),
        CaseCategory::Legal,
        "$sarkhan.counter[\"loyalty\"] = 8;\n$friendly.power = 3;\n$friendly.toughness = 4;\n$target.power = 2;",
    );
    run(
        &actions(
            SARKHAN,
            "A activate $sarkhan ability printed 1; A cast \"Elvish Warrior\" as $late;",
        ),
        CaseCategory::Legal,
        "$late.power = 2;\n$late.toughness = 3;",
    );
    run(
        &actions(
            SARKHAN,
            "A activate $sarkhan ability printed 1; A cast \"Elvish Warrior\" as $late; A attack [$late] at B;",
        ),
        CaseCategory::Illegal,
        "",
    );
    run(
        &actions(
            SARKHAN,
            "A activate $sarkhan ability printed 1; A activate $sarkhan ability printed 2 targeting $target;",
        ),
        CaseCategory::Illegal,
        "",
    );
}

pub(crate) fn spellduster_requires_white_mana_an_enchantment_target_and_evades_ground_blockers() {
    let source = include_str!("../../../compliance/cases/sets/EVE/kithkin-spellduster.mtg");
    let activation = "A activate $spellduster ability printed 2 hold creating $activation choosing { sacrifice = $spellduster; target_group 1 = [$target]; };";
    let wrong_mana = source.replace("colorless: 1, white: 1", "colorless: 1, green: 1");
    run(&actions(&wrong_mana, activation), CaseCategory::Illegal, "");
    run(
        &actions(source, &activation.replace("[$target]", "[$flyer]")),
        CaseCategory::Illegal,
        "",
    );
    let flyer = "card \"Aven Envoy\" as $flyer";
    assert!(source.contains(flyer), "printed flying blocker anchor");
    let ground = source.replace(flyer, "card \"Dwarven Trader\" as $flyer");
    run(
        &actions(
            &ground,
            "A attack [$spellduster] at B hold; B block [$flyer -> $spellduster];",
        ),
        CaseCategory::Illegal,
        "",
    );
}

pub(crate) fn song_mad_ruins_cannot_make_mana_before_untapping() {
    run(
        &actions(SONG, "A play $entering face back;"),
        CaseCategory::Legal,
        "$entering.tapped = true;",
    );
    run(
        &actions(
            SONG,
            "A play $entering face back; A activate $entering ability printed 2;",
        ),
        CaseCategory::Illegal,
        "",
    );
}
