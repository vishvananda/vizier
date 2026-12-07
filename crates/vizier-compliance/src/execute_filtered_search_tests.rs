//! A library search whose found card must match a required subtype.
//!
//! The paired set case proves the ordinary search. These counterexamples fence
//! the choice: only a card carrying the subtype is eligible, and finding
//! nothing stays legal.

use crate::execute_source;

/// `library` lists the searching player's library cards and `choice` is the
/// answer to the search decision.
fn source(library: &str, choice: &str) -> Vec<u8> {
    format!(
        r#"compliance = 3;
id = "local.filtered-search";
case = "filtered library search";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["local"];
covers = ["701.17a", "701.23a"];

definitions {{
  card @lore {{
    name = "Local Lore";
    mana_cost = [generic 1, colored green 1];
    types = [sorcery];
    abilities {{ spell search_controller_library_to_battlefield subtype forest; }}
  }}
  card @forest {{ name = "Local Forest"; types = [land]; subtypes = [forest]; }}
  card @island {{ name = "Local Island"; types = [land]; subtypes = [island]; }}
  card @artifact {{ name = "Local Artifact"; types = [artifact]; }}
}}

state {{
{library}
  mana A = {{ green: 1, colorless: 1 }};
}}

actions {{
  A cast "Local Lore" as $lore;
{choice}
}}
"#
    )
    .into_bytes()
}

const MIXED_LIBRARY: &str = concat!(
    "  card @forest as $forest { owner = A; zone = library; }\n",
    "  card @island as $island { owner = A; zone = library; }\n",
    "  card @artifact as $artifact { owner = A; zone = library; }"
);

fn run(library: &str, choice: &str) -> (u8, String) {
    let result = execute_source(&source(library, choice), "filtered-search.mtg");
    (result.code, String::from_utf8_lossy(&result.output).into())
}

pub(super) fn only_a_card_with_the_required_subtype_is_eligible() {
    crate::flashback_packet_tests::search_can_fail_to_find_and_rejects_nonbasic_or_opposing_land();
    let (code, output) = run(MIXED_LIBRARY, "  A choose for $lore choice 0 = $forest;");
    assert_eq!(code, 0, "{output}");
    assert!(
        output.contains("battlefield.objects = [$forest];"),
        "{output}"
    );
    assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");

    for ineligible in ["$island", "$artifact"] {
        let (code, output) = run(
            MIXED_LIBRARY,
            &format!("  A choose for $lore choice 0 = {ineligible};"),
        );
        assert_ne!(code, 0, "found {ineligible}: {output}");
    }
}

/// With nothing eligible the search offers no choice at all, and the spell
/// still shuffles.
pub(super) fn a_library_without_the_subtype_still_shuffles() {
    let (code, output) = run(
        "  card @island as $island { owner = A; zone = library; }",
        "",
    );
    assert_eq!(code, 0, "{output}");
    assert!(output.contains("\nlegal;"), "{output}");
    assert!(
        output.contains("A.library.objects = [$island];"),
        "{output}"
    );
    assert!(output.contains("A.library.identity_epoch = 1;"), "{output}");
}

#[test]
fn legacy_entry_wording_searches_snow_basics_on_both_paths() {
    let source = include_str!("testdata/entry-basic-search-legacy-original.mtg");
    let expected = include_str!("testdata/entry-basic-search-legacy-original.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    let native = run(
        source.as_bytes(),
        "legacy-entry-search",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source.as_bytes(),
        "legacy-entry-search",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8(native.output).unwrap();
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}:\n{output}"
        );
    }
}
