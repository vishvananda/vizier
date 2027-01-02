use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::command;
use crate::admission::admit_set;

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);
const BEAR_ID: &str = "00000000-0000-4000-8000-000000000001";
const GUILDGATE_ID: &str = "ad1712d8-809f-410c-8b91-ffe6fb8a69a1";
const BOLT_ID: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const NEST_ID: &str = "00000000-0000-4000-8000-000000000002";

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "vizier-refresh-sets-{}-{}",
            std::process::id(),
            NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&path).expect("fresh fixture");
        let fixture = Self(path);
        let bear = serde_json::json!({
            "object": "card", "lang": "en", "oracle_id": BEAR_ID,
            "name": "Any Bear", "layout": "normal", "type_line": "Creature — Bear",
            "mana_cost": "{1}{G}", "oracle_text": "", "power": "2", "toughness": "2",
        });
        // Compact dual-color mana choices must compile and render.
        let guildgate = serde_json::json!({
            "object": "card", "lang": "en", "oracle_id": GUILDGATE_ID,
            "name": "Azorius Guildgate", "layout": "normal", "type_line": "Land — Gate",
            "mana_cost": "", "oracle_text": "This land enters tapped.\n{T}: Add {W} or {U}.",
            "colors": [], "color_identity": ["U", "W"], "produced_mana": ["U", "W"],
        });
        fs::write(
            fixture.0.join("source.jsonl"),
            format!("{bear}\n{guildgate}\n"),
        )
        .expect("source");
        for (code, collector) in [("ARN", 1), ("ATQ", 7)] {
            fs::write(
                fixture.0.join(format!("{code}.json")),
                serde_json::json!({
                    "schema_version": 1, "set_code": code, "oracle_release": "test",
                    "oracle_sha256": "0".repeat(64), "membership_sha256": "0".repeat(64),
                    "printing_count": 1, "oracle_card_count": 1,
                    "cards": [{"name": "Any Bear", "oracle_id": BEAR_ID,
                               "collector_numbers": [collector]}],
                })
                .to_string(),
            )
            .expect("inventory");
        }
        fixture
    }

    fn arguments(&self, prefix: &str, codes: &[&str]) -> Vec<OsString> {
        let mut arguments = vec![self.0.join("source.jsonl").into_os_string()];
        for code in codes {
            arguments.extend([
                self.0.join(format!("{code}.json")).into_os_string(),
                self.0
                    .join(format!("{prefix}/{code}.jsonl"))
                    .into_os_string(),
                self.0
                    .join(format!("{prefix}/{code}.audit.json"))
                    .into_os_string(),
            ]);
        }
        arguments
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).expect("remove owned fixture");
    }
}

#[test]
fn batch_refresh_matches_single_set_candidate_and_audit_bytes() {
    let fixture = Fixture::new();
    for code in ["ARN", "ATQ"] {
        command(&mut fixture.arguments("single", &[code]).into_iter(), false)
            .expect("single refresh");
    }
    command(
        &mut fixture.arguments("batch", &["ARN", "ATQ"]).into_iter(),
        true,
    )
    .expect("batch refresh");
    for code in ["ARN", "ATQ"] {
        for suffix in ["jsonl", "audit.json"] {
            assert_eq!(
                fs::read(fixture.0.join(format!("single/{code}.{suffix}"))).expect("single"),
                fs::read(fixture.0.join(format!("batch/{code}.{suffix}"))).expect("batch"),
            );
        }
        let candidate =
            fs::read_to_string(fixture.0.join(format!("batch/{code}.jsonl"))).expect("candidate");
        let card: serde_json::Value = serde_json::from_str(candidate.trim()).expect("one card");
        assert_eq!(card["set"], code);
        assert_eq!(card["oracle_id"], BEAR_ID);
    }
}

#[test]
fn batch_refresh_rejects_late_invalid_inventory_before_writing_outputs() {
    let fixture = Fixture::new();
    let path = fixture.0.join("ATQ.json");
    let source = fs::read_to_string(&path).expect("inventory");
    fs::write(path, source.replace("Any Bear", "Wrong Name")).expect("mismatched inventory");
    let error = command(
        &mut fixture.arguments("batch", &["ARN", "ATQ"]).into_iter(),
        true,
    )
    .expect_err("late failure");
    assert!(matches!(error, super::ToolError::SetImport(_)));
    assert!(!fixture.0.join("batch").exists());
}

#[test]
fn refresh_requires_complete_output_triples_and_single_set_arity() {
    let fixture = Fixture::new();
    for (batch, count) in [(true, 1), (true, 2), (true, 3), (true, 5), (false, 5)] {
        let mut arguments = fixture.arguments("invalid", &["ARN", "ATQ"]);
        arguments.truncate(count);
        let error = command(&mut arguments.into_iter(), batch).expect_err("invalid arguments");
        assert!(matches!(error, super::ToolError::Usage));
        assert!(!fixture.0.join("invalid").exists());
    }
}

#[test]
fn a_set_without_a_compiled_card_gets_an_empty_list() {
    let fixture = Fixture::new();
    let joke = serde_json::json!({
        "object": "card", "lang": "en", "oracle_id": NEST_ID,
        "name": "Any Joke", "layout": "normal", "type_line": "Sorcery",
        "mana_cost": "{1}", "oracle_text": "Sing a song about this card.", "colors": [],
    });
    fs::write(fixture.0.join("source.jsonl"), format!("{joke}\n")).expect("source");
    fs::write(
        fixture.0.join("UNH.json"),
        serde_json::json!({
            "schema_version": 1, "set_code": "UNH", "oracle_release": "test",
            "oracle_sha256": "0".repeat(64), "membership_sha256": "0".repeat(64),
            "printing_count": 1, "oracle_card_count": 1,
            "cards": [{"name": "Any Joke", "oracle_id": NEST_ID, "collector_numbers": [1]}],
        })
        .to_string(),
    )
    .expect("inventory");
    command(&mut fixture.arguments("none", &["UNH"]).into_iter(), false).expect("refresh");
    assert_eq!(
        fs::read(fixture.0.join("none/UNH.jsonl")).expect("list"),
        b""
    );
}

#[test]
fn refresh_keeps_compiled_cards_whose_rules_text_renders() {
    let fixture = Fixture::new();
    fs::write(
        fixture.0.join("C13.json"),
        serde_json::json!({
            "schema_version": 1, "set_code": "C13", "oracle_release": "test",
            "oracle_sha256": "0".repeat(64), "membership_sha256": "0".repeat(64),
            "printing_count": 2, "oracle_card_count": 2,
            "cards": [
                {"name": "Any Bear", "oracle_id": BEAR_ID, "collector_numbers": [1]},
                {"name": "Azorius Guildgate", "oracle_id": GUILDGATE_ID,
                 "collector_numbers": [2]},
            ],
        })
        .to_string(),
    )
    .expect("inventory");
    command(&mut fixture.arguments("mixed", &["C13"]).into_iter(), false).expect("refresh");

    let candidates = fs::read_to_string(fixture.0.join("mixed/C13.jsonl")).expect("candidates");
    let candidates = candidates
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("candidate"))
        .collect::<Vec<_>>();
    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().any(|card| card["oracle_id"] == BEAR_ID));
    assert!(
        candidates
            .iter()
            .any(|card| card["oracle_id"] == GUILDGATE_ID)
    );

    let audit: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(fixture.0.join("mixed/C13.audit.json")).expect("audit"),
    )
    .expect("audit JSON");
    assert_eq!(audit["status_counts"]["parsed"], 2);
    let guildgate = audit["cards"]
        .as_array()
        .expect("cards")
        .iter()
        .find(|card| card["oracle_id"] == GUILDGATE_ID)
        .expect("guildgate row");
    assert_eq!(guildgate["status"], "parsed");
}

#[test]
fn admission_keeps_cards_with_renderable_mana_choices() {
    let card = |oracle_id: &str, name: &str, oracle_text: &str| {
        serde_json::from_value::<vizier_content_magic_compiler::CardSource>(serde_json::json!({
            "oracle_id": oracle_id, "name": name, "layout": "normal", "type_line": "Land", "mana_cost": "",
            "oracle_text": oracle_text, "colors": [],
        }))
        .expect("card source")
    };
    let cards = [
        card(
            GUILDGATE_ID,
            "Two Gates",
            "{T}: Add {W} or {U}.\n{T}: Add {B} or {R}.",
        ),
        card(BEAR_ID, "One Gate", "{T}: Add {G} or {W}."),
    ];
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("ruleset");
    let admission = admit_set(&cards, &ruleset).expect("admission");
    assert_eq!(admission.admitted.len(), 2);
    let diagnostics = admission
        .coverage
        .cards
        .iter()
        .map(|coverage| (coverage.oracle_id.as_str(), coverage.diagnostics.len()))
        .collect::<Vec<_>>();
    assert_eq!(diagnostics, [(GUILDGATE_ID, 0), (BEAR_ID, 0)]);
    assert!(admission.coverage.by_reason.is_empty());
    assert!(admission.coverage.cards.iter().all(|coverage| {
        coverage.status == vizier_content_magic_compiler::CoverageStatus::Parsed
    }));
}

/// A set can print a card whose named card is only in another set.
#[test]
fn a_card_that_a_set_names_is_linked_and_recorded() {
    let fixture = Fixture::new();
    let nest = serde_json::json!({
        "object": "card", "lang": "en", "oracle_id": NEST_ID,
        "name": "Bear Nest", "layout": "normal", "type_line": "Sorcery",
        "mana_cost": "{G}", "oracle_text": "Conjure a card named Lightning Bolt into your hand.",
        "colors": ["G"], "color_identity": ["G"],
    });
    // The grammar reads only the names of printed cards.
    let bolt = serde_json::json!({
        "object": "card", "lang": "en", "oracle_id": BOLT_ID,
        "name": "Lightning Bolt", "layout": "normal", "type_line": "Instant",
        "mana_cost": "{R}", "oracle_text": "Lightning Bolt deals 3 damage to any target.",
        "colors": ["R"], "color_identity": ["R"],
    });
    // A card of another name that mentions the named one is not decoded, so
    // its Vanguard fields refuse nothing.
    let avatar = serde_json::json!({
        "object": "card", "lang": "en", "oracle_id": "00000000-0000-4000-8000-000000000003",
        "name": "Lightning Bolt Avatar", "layout": "vanguard",
        "hand_modifier": "+1", "life_modifier": "-2",
    });
    let source = fixture.0.join("source.jsonl");
    let cards = fs::read_to_string(&source).expect("source");
    fs::write(&source, format!("{cards}{nest}\n{avatar}\n{bolt}\n")).expect("source with the nest");
    let inventory = fs::read_to_string(fixture.0.join("ARN.json")).expect("inventory");
    fs::write(
        fixture.0.join("ARN.json"),
        inventory
            .replace(BEAR_ID, NEST_ID)
            .replace("Any Bear", "Bear Nest"),
    )
    .expect("inventory of the nest");
    command(&mut fixture.arguments("named", &["ARN"]).into_iter(), false).expect("refresh");
    let read = |suffix: &str| {
        fs::read_to_string(fixture.0.join(format!("named/ARN.{suffix}"))).expect("output")
    };
    let candidates = read("jsonl");
    assert_eq!(candidates.lines().count(), 1);
    let audit: serde_json::Value = serde_json::from_str(&read("audit.json")).expect("audit");
    assert!(candidates.contains("Bear Nest"), "{audit}");
    assert_eq!(audit["cards"][0]["status"], "parsed");
    assert_eq!(audit["cards"][0]["named_cards"][0]["oracle_id"], BOLT_ID);
}

#[test]
fn refresh_carries_the_lit_numbers_of_an_inventory_card() {
    let fixture = Fixture::new();
    let path = fixture.0.join("ARN.json");
    let inventory = fs::read_to_string(&path).expect("inventory");
    fs::write(
        &path,
        inventory.replace(
            "\"name\":",
            "\"attraction_light_sets\":[[2,6],[3,6]],\"name\":",
        ),
    )
    .expect("inventory with lit numbers");
    command(&mut fixture.arguments("lit", &["ARN"]).into_iter(), false).expect("refresh");
    let candidate = fs::read_to_string(fixture.0.join("lit/ARN.jsonl")).expect("candidate");
    let card: serde_json::Value = serde_json::from_str(candidate.trim()).expect("one card");
    assert_eq!(
        card["attraction_light_sets"],
        serde_json::json!([[2, 6], [3, 6]])
    );
}
