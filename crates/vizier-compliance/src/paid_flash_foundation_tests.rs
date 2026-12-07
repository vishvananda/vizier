//! Paired native and recipient execution includes issued payment handles,
//! both recipients' serialized views and independent recipient-root reconstruction.
#[test]
fn paid_flash_generic_cases_agree_through_both_recipient_views() {
    verify(&[
        ("foundation/02-casting/paid-flash-sorcery", 0),
        ("foundation/02-casting/paid-flash-normal", 0),
        ("foundation/02-casting/paid-flash-underpayment", 1),
        ("foundation/02-casting/paid-flash-near-miss", 1),
        ("foundation/02-casting/paid-flash-creature", 0),
        ("foundation/02-casting/paid-flash-response", 0),
    ]);
}

pub(crate) fn paid_flash_exemplars_agree_through_both_recipient_views() {
    verify(&[
        ("sets/INV/ghitu-fire", 0),
        ("sets/INV/rout", 0),
        ("sets/OTJ/mystical-tether", 0),
        ("sets/VOW/oakshade-stalker-moonlit-ambusher", 0),
    ]);
}

pub(crate) fn canonical_entry_boundaries_show_night_face_and_artifact_exile() {
    use crate::{
        CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
        execute_fixture_with_path, observe, parse_input,
    };
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Oakshade Stalker // Moonlit Ambusher",
            "Generic Nightbound Permanent",
            "Fearful Villager // Fearsome Werewolf",
            "Shock",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Mystical Tether",
        ],
        &oracle(),
    )
    .unwrap();
    for (source, count, alias, expected_name, expected_zone) in [
        (
            include_str!(
                "../../../compliance/cases/sets/VOW/oakshade-stalker-moonlit-ambusher.mtg"
            ),
            3,
            "subject",
            Some("Moonlit Ambusher"),
            vizier_protocol::vizier::test::compliance::v1::ZoneKind::Battlefield,
        ),
        (
            include_str!("../../../compliance/cases/sets/OTJ/mystical-tether.mtg"),
            6,
            "target",
            None,
            vizier_protocol::vizier::test::compliance::v1::ZoneKind::Exile,
        ),
    ] {
        let parsed = parse_input(source, "paid-flash-entry.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let mut input = elaborate_input(parsed, &pack).unwrap();
        input.actions.truncate(count);
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(
                result.report.category,
                CaseCategory::Legal,
                "{:?}",
                result.report
            );
            let observation = observe(&result, &input).unwrap();
            let object = observation
                .state
                .as_ref()
                .unwrap()
                .objects
                .iter()
                .find(|o| o.alias == alias)
                .unwrap();
            assert_eq!(object.zone.as_ref().unwrap().kind(), expected_zone);
            if let Some(name) = expected_name {
                assert_eq!(
                    object.characteristics.as_ref().unwrap().name.as_deref(),
                    Some(name)
                );
            }
        }
    }
}

fn oracle() -> Vec<vizier_content_magic::CardSource> {
    include_str!("../../../fixtures/cards/foundation/paid-flash-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn verify(cases: &[(&str, u8)]) {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let cases = cases
        .iter()
        .map(|(name, expected)| {
            let path = root.join(format!("{name}.mtg"));
            (path.clone(), std::fs::read(path).unwrap(), *expected)
        })
        .collect::<Vec<_>>();
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle()).unwrap();
    for (path, source, expected) in cases {
        let name = path.to_str().unwrap();
        let native = run(&source, name, crate::ExecutionPath::Native);
        let recipient = run(&source, name, crate::ExecutionPath::PlayerView);
        for result in [&native, &recipient] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, expected, "{name}: {output}");
            if expected == 0 {
                for fact in std::fs::read_to_string(path.with_extension("check"))
                    .unwrap()
                    .lines()
                    .filter(|l| !l.is_empty())
                {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "{name}: missing {fact}\n{output}"
                    );
                }
            }
        }
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{name}");
        }
    }
}

pub(crate) fn ghitu_fire_pays_both_chosen_x_and_the_timing_surcharge() {
    use crate::{
        CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
        execute_fixture_with_path, parse_input,
    };
    let source = include_str!("../../../compliance/cases/sets/INV/ghitu-fire.mtg");
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Ghitu Fire",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &oracle(),
    )
    .unwrap();
    for (mana, expected) in [(5, CaseCategory::Legal), (4, CaseCategory::Illegal)] {
        let source = source.replace("colorless: 5", &format!("colorless: {mana}"));
        let parsed = parse_input(&source, "ghitu-flash-cost.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &input,
                path,
            )
            .unwrap();
            assert_eq!(result.report.category, expected, "{:?}", result.report);
            if expected == CaseCategory::Legal {
                let player = result.fixture.players["A"];
                assert_eq!(
                    result.fixture.engine.state().active_instance().players[&player]
                        .mana
                        .iter()
                        .map(|unit| unit.amount.get())
                        .sum::<i64>(),
                    0
                );
            }
        }
    }
}

#[test]
fn hypothetical_paid_flash_requires_the_exact_color() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "paid-flash-colored",
            include_bytes!("testdata/paid-flash-colored.mtg"),
            include_str!("testdata/paid-flash-colored.check"),
        ),
        (
            "paid-flash-wrong-color",
            include_bytes!("testdata/paid-flash-wrong-color.mtg"),
            include_str!("testdata/paid-flash-wrong-color.check"),
        ),
    ]);
}
