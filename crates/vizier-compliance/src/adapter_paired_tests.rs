use super::*;
use std::io::{BufRead, Cursor, Read};
#[path = "attack_pump_template_tests.rs"]
mod attack_pump_template;

#[test]
fn paired_batch_keeps_independent_fixtures_and_rejects_unknown_boundaries() {
    crate::death_counter_packet_tests::canonical_cases_agree_through_both_recipients();

    crate::aura_activation_packet_tests::temporary_keywords_and_modifiers_expire_and_restrict_targets();
    crate::player_view_council_dilemma_tests::canonical_exemplars_agree_through_both_adapters();
    crate::noncreature_oil_foundation_tests::foundations_and_exemplar_agree_through_recipients();
    attack_pump_template::generated_cases_agree_through_both_recipients();
    crate::time_travel_foundation_tests::time_travel_exemplars_agree_through_player_view();
    crate::time_travel_foundation_tests::time_travel_foundations_agree_through_player_view();
    crate::required_block_foundation_tests::required_blocks_and_competing_requirements_agree_through_recipients();
    crate::corpus_snow_ward_packet_tests::sacrificed_floating_mana_replays_and_rebuilds_for_both_recipients();
    crate::snow_activation_packet_tests::canonical_cards_agree_through_both_recipients();
    crate::transmute_foundation_tests::foundations_and_exemplars_agree_through_both_recipients();
    let source = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
    ));
    let native = execute_source_with_path(source, "paired", ExecutionPath::Native);
    let recipient = execute_source_with_path(source, "paired", ExecutionPath::PlayerView);
    assert_eq!(native.code, 0);
    assert_eq!(recipient.code, 0);
    let mut request = b"MTCB 2\n".to_vec();
    for (id, prefix) in [
        b"native\n".as_slice(),
        b"player-view\n",
        b"native\n",
        b"player-view\n",
        b"unknown\n",
    ]
    .iter()
    .enumerate()
    {
        request
            .extend_from_slice(format!("CASE {id} {}\n", prefix.len() + source.len()).as_bytes());
        request.extend_from_slice(prefix);
        request.extend_from_slice(source);
        request.push(b'\n');
    }
    let mut output = Vec::new();
    run_batch_paired(&mut Cursor::new(request), &mut output).unwrap();
    let mut output = Cursor::new(output);
    let mut header = String::new();
    output.read_line(&mut header).unwrap();
    let length = header
        .split_whitespace()
        .last()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let mut metadata = vec![0; length + 1];
    output.read_exact(&mut metadata).unwrap();
    for (id, expected) in [
        Some(&native),
        Some(&recipient),
        Some(&native),
        Some(&recipient),
        None,
    ]
    .iter()
    .enumerate()
    {
        header.clear();
        output.read_line(&mut header).unwrap();
        let fields = header.split_whitespace().collect::<Vec<_>>();
        assert_eq!(fields[0], "RESULT");
        assert_eq!(fields[1], id.to_string());
        let code = fields[2].parse::<u8>().unwrap();
        let mut payload = vec![0; fields[3].parse::<usize>().unwrap()];
        output.read_exact(&mut payload).unwrap();
        let mut newline = [0];
        output.read_exact(&mut newline).unwrap();
        assert_eq!(newline, [b'\n']);
        if let Some(expected) = expected {
            assert_eq!(code, expected.code);
            assert_eq!(payload, expected.output);
        } else {
            assert_eq!(code, 2);
            assert!(
                String::from_utf8(payload)
                    .unwrap()
                    .contains("boundary selector")
            );
        }
    }
    assert_eq!(
        usize::try_from(output.position()).unwrap(),
        output.get_ref().len()
    );
}

#[test]
fn paired_envelope_preserves_the_original_source_byte_limit() {
    crate::corpus_aura_mana_review_tests::aura_choices_and_restrictions();
    crate::aura_activation_packet_tests::attachment_timing_target_domain_and_second_activation_limit_agree();
    crate::player_view_council_dilemma_tests::numeric_ballots_and_near_misses_agree_through_both_adapters();
    crate::player_view_rebel_search_tests::recruitment_foundations_agree_through_player_view();
    crate::player_view_rebel_search_tests::recruitment_exemplars_agree_through_player_view();
    crate::required_block_foundation_tests::optional_and_impossible_blocks_agree_through_recipients(
    );
    for source_length in [MAXIMUM_INPUT_BYTES, MAXIMUM_INPUT_BYTES + 1] {
        // A comment reaches the lexer without constructing a game fixture.
        let source = [b"native\n#".as_slice(), &vec![b'x'; source_length - 1]].concat();
        let mut request = format!("MTCB 2\nCASE 1 {}\n", source.len()).into_bytes();
        request.extend_from_slice(&source);
        request.push(b'\n');
        let mut output = Vec::new();
        run_batch_paired(&mut Cursor::new(request), &mut output).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert_eq!(
            text.contains("case exceeds the input byte limit"),
            source_length > MAXIMUM_INPUT_BYTES
        );
        assert!(text.contains("RESULT 1 2 "));
    }
}

#[test]
fn optional_rummage_continuations_agree_through_both_recipients() {
    crate::corpus_aura_mana_review_tests::mantle_duration_and_repeat();
    crate::aura_activation_packet_tests::attached_resolution_choices_and_departure_agree();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let cases = ["rummage-accept", "rummage-decline", "rummage-empty"].map(|name| {
        let path = root.join(format!("compliance/cases/foundation/valiant/{name}.mtg"));
        (
            name,
            std::fs::read(&path).unwrap(),
            std::fs::read_to_string(path.with_extension("check")).unwrap(),
        )
    });
    let sources = cases
        .iter()
        .map(|(_, source, _)| source.as_slice())
        .collect::<Vec<_>>();
    let mut run = fixture_session_for_sources(&sources).unwrap();
    for (name, source, check) in cases {
        let native = run(&source, name, ExecutionPath::Native);
        let recipient = run(&source, name, ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("recipient", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{name} {boundary}: {output}");
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{name} {boundary}: missing {expected}"
                );
            }
        }
        assert_eq!(native.output, recipient.output, "{name}");
    }
}

#[test]
fn additional_tap_cost_public_picks_agree_through_both_recipients() {
    crate::conditional_aura_packet_tests::assert_packet_contracts();
    crate::aura_activation_packet_tests::tap_attachment_costs_and_paid_exclusion_agree();
    crate::aura_activation_packet_tests::attachment_color_and_activation_limits_agree();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/04-mana"
    ));
    let names = [
        "additional-tap-creature-pays",
        "additional-tap-creature-rejects-self",
        "additional-tap-creature-rejects-tapped",
        "additional-tap-creature-rejects-foreign",
        "additional-tap-creature-rejects-noncreature",
        "additional-tap-permanent-pays",
        "additional-tap-permanent-rejects-tapped",
        "additional-tap-permanent-rejects-foreign",
    ];
    let sources = names.map(|name| std::fs::read(root.join(format!("{name}.mtg"))).unwrap());
    let mut run =
        fixture_session_for_sources(&sources.iter().map(Vec::as_slice).collect::<Vec<_>>())
            .unwrap();
    for (name, source) in names.iter().zip(&sources) {
        let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
        let expected_code = u8::from(check.starts_with("illegal;"));
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = run(source, name, path);
            let output = String::from_utf8(result.output).unwrap();
            assert_eq!(result.code, expected_code, "{name} {path:?}: {output}");
            if expected_code == 0 {
                for expected in check.lines().filter(|line| !line.is_empty()) {
                    assert!(
                        output.lines().any(|line| line == expected),
                        "{name} {path:?}: missing {expected}\n{output}"
                    );
                }
            }
        }
    }
}
