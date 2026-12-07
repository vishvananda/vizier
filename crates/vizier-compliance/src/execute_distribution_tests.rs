//! A spell whose X is fixed as it is cast and divided among its targets.
//!
//! The paired set case proves the ordinary division. These counterexamples
//! fence the announcement: the chosen X must equal the quantity that defines
//! it, and every chosen target must receive a positive share of exactly that
//! total.

type FixtureSession = Box<dyn FnMut(&[u8], &str) -> crate::AdapterResult>;

thread_local! {
    static FIXTURES: std::cell::RefCell<FixtureSession> =
        std::cell::RefCell::new(Box::new(crate::adapter::fixture_session()));
}

/// `graveyard` lists the opponent card definitions in their graveyard and
/// `choices` is the announcement body of the cast action.
fn source(graveyard: &str, choices: &str) -> Vec<u8> {
    format!(
        r#"compliance = 3;
id = "local.distribution";
case = "divided counters";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["local"];
covers = ["107.3", "107.3i", "601.2d"];

definitions {{
  card @spoils {{
    name = "Local Distributor";
    mana_cost = [variable 1, colored black 1];
    types = [sorcery];
    abilities {{ spell distribute_x_counters_by_opponent_graveyard plus_one_plus_one target creature; }}
  }}
  card @artifact {{ name = "Local Artifact"; types = [artifact]; }}
  card @creature {{ name = "Local Creature"; types = [creature]; power = 2; toughness = 2; }}
  card @land {{ name = "Local Land"; types = [land]; }}
  card @target {{ name = "Local Target"; types = [creature]; power = 1; toughness = 1; }}
}}

state {{
{graveyard}
  card @target as $first {{ owner = A; controller = A; zone = battlefield; }}
  card @target as $second {{ owner = A; controller = A; zone = battlefield; }}
  mana A = {{ black: 1, colorless: 3 }};
}}

actions {{
  A cast "Local Distributor" as $spoils choosing {{
{choices}
  }};
}}
"#
    )
    .into_bytes()
}

/// Two artifact and/or creature cards plus a land the count must ignore.
const TWO_COUNTED_CARDS: &str = concat!(
    "  card @artifact as $artifact { owner = B; zone = graveyard; }\n",
    "  card @creature as $graveyard_creature { owner = B; zone = graveyard; }\n",
    "  card @land as $land { owner = B; zone = graveyard; }"
);

fn run(graveyard: &str, choices: &str) -> (u8, String) {
    let result = FIXTURES
        .with(|session| session.borrow_mut()(&source(graveyard, choices), "distribution.mtg"));
    (result.code, String::from_utf8_lossy(&result.output).into())
}

#[test]
fn every_positive_division_of_the_defined_x_is_announceable() {
    for (choices, expected) in [
        (
            "    target_group 1 = [$first, $second];\n    divisions 1 = [1, 1];\n    variable x = 2;",
            (
                "$first.counter[\"+1/+1\"] = 1;",
                "$second.counter[\"+1/+1\"] = 1;",
            ),
        ),
        (
            "    target_group 1 = [$first];\n    divisions 1 = [2];\n    variable x = 2;",
            ("$first.counter[\"+1/+1\"] = 2;", "$first.power = 3;"),
        ),
    ] {
        let (code, output) = run(TWO_COUNTED_CARDS, choices);
        assert_eq!(code, 0, "{output}");
        assert!(output.contains("\nlegal;"), "{output}");
        assert!(output.contains(expected.0), "{output}");
        assert!(output.contains(expected.1), "{output}");
    }
}

#[test]
fn chosen_x_must_equal_the_counted_graveyard_cards() {
    for x in ["1", "3", "0"] {
        let choices = format!(
            "    target_group 1 = [$first, $second];\n    divisions 1 = [1, 1];\n    variable x = {x};"
        );
        let (code, output) = run(TWO_COUNTED_CARDS, &choices);
        assert_ne!(code, 0, "announced X of {x}: {output}");
    }
}

#[test]
fn an_empty_opponent_graveyard_fixes_x_at_zero_with_no_targets() {
    let (code, output) = run(
        "  card @land as $land { owner = B; zone = graveyard; }",
        "    target_group 1 = [];\n    variable x = 0;",
    );
    assert_eq!(code, 0, "{output}");
    assert!(output.contains("\nlegal;"), "{output}");
    assert!(!output.contains("counter[\"+1/+1\"]"), "{output}");
}

#[test]
fn every_chosen_target_needs_one_share_of_exactly_x() {
    crate::madness_magecraft_speed_packet_tests::eruption_requires_positive_shares_totaling_four();
    for choices in [
        // The shares must total X.
        "    target_group 1 = [$first, $second];\n    divisions 1 = [1, 2];\n    variable x = 2;",
        // No target may be chosen and then given nothing.
        "    target_group 1 = [$first, $second];\n    divisions 1 = [2, 0];\n    variable x = 2;",
        // Every chosen target needs a share.
        "    target_group 1 = [$first, $second];\n    divisions 1 = [2];\n    variable x = 2;",
        // A target cannot be chosen without any division at all.
        "    target_group 1 = [$first, $second];\n    variable x = 2;",
    ] {
        let (code, output) = run(TWO_COUNTED_CARDS, choices);
        assert_ne!(code, 0, "accepted {choices}: {output}");
    }
}
