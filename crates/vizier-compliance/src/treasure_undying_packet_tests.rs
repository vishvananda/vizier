//! Recipient impact: this packet composes existing entry triggers, predefined
//! Treasure mana costs, another-controlled-creature entry life gain, self pump,
//! combat prohibition and undying. Owners are `compiler_triggers`,
//! `compiler_activated`, `token_creation`, the mana evaluator and undying owner.
//! Positive/negative proof uses the eight assigned set cases and their linked
//! `foundation.effects.treasure_created_and_spent` and
//! `foundation.effects.treasure_artifact_characteristics`,
//! `foundation.effects.other_creature_entry_life` and
//! `foundation.effects.activated_self_pump`,
//! `foundation.undying.owner-return`/`foundation.undying.counter-near-miss` and
//! `foundation.combat.attached_combat_prohibition_rejects_block`.
//! No representation changes. Native evidence is not `PlayerView` admission;
//! recipient support remains unverified without an exact integration report.
use crate::{CaseCategory, CasePackCompiler};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const TREASURES: [&str; 5] = [
    include_str!("../../../compliance/cases/sets/XLN/wily-goblin.mtg"),
    include_str!("../../../compliance/cases/sets/WOE/redcap-thief.mtg"),
    include_str!("../../../compliance/cases/sets/RIX/brazen-freebooter.mtg"),
    include_str!("../../../compliance/cases/sets/XLN/sailor-of-means.mtg"),
    include_str!("../../../compliance/cases/sets/LCI/plundering-pirate.mtg"),
];
const INNKEEPER: &str = include_str!("../../../compliance/cases/sets/AFR/prosperous-innkeeper.mtg");
const GHOUL: &str = include_str!("../../../compliance/cases/sets/DKA/sightless-ghoul.mtg");
const SHADE: &str = include_str!("../../../compliance/cases/sets/AVR/evernight-shade.mtg");

fn run(source: &str, count: usize, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Wily Goblin",
            "Expedite",
            "Reach Through Mists",
            "Nighthaze",
            "Ambush Viper",
            "Redcap Thief",
            "Bandage",
            "Urza's Bauble",
            "Brazen Freebooter",
            "Sailor of Means",
            "Plundering Pirate",
            "Charge Through",
            "Prosperous Innkeeper",
            "Sightless Ghoul",
            "Evernight Shade",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let mut parsed = crate::parse_input(source, "treasure-undying-review.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let result =
        crate::execute_fixture(crate::build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, expected, "{:?}", result.report);
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        result.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if expected == CaseCategory::Legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(!matches!(
            result.report.diagnostic.as_deref(),
            Some("no_priority" | "priority_unavailable")
        ));
    }
    crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

pub(crate) fn treasure_creation_waits_for_entry_trigger_and_mana_sacrifices_immediately() {
    for source in TREASURES {
        for count in [1, 3] {
            let output = run(source, count, CaseCategory::Legal);
            assert!(!output.contains("$created_token_1"), "{output}");
        }
        facts(
            &run(source, 5, CaseCategory::Legal),
            &[
                "$created_token_1.zone = battlefield;",
                "$created_token_1.tapped = false;",
                "$created_token_1.card_types = [\"Artifact\"];",
            ],
        );
        let output = run(source, 6, CaseCategory::Legal);
        assert!(!output.contains("$created_token_1"), "{output}");
        facts(&output, &["stack.objects = [];"]);
        facts(
            &run(source, usize::MAX, CaseCategory::Legal),
            &["$payment.zone = A.graveyard;", "$drawn.zone = A.hand;"],
        );
    }
}

pub(crate) fn innkeeper_excludes_self_opponents_and_noncreatures_and_repeats() {
    facts(
        &run(INNKEEPER, usize::MAX, CaseCategory::Legal),
        &["A.life = 25;", "B.life = 20;"],
    );
    let alone = INNKEEPER.replace(
        "  card \"Prosperous Innkeeper\" as $observer { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }\n", ""
    );
    facts(
        &run(
            &actions(&alone, "A cast $innkeeper;"),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["A.life = 20;"],
    );
}

pub(crate) fn undying_preserves_owner_and_second_death_stays_in_graveyard() {
    for (source, alias, power) in [(GHOUL, "ghoul", 3), (SHADE, "returned", 2)] {
        let output = run(source, usize::MAX, CaseCategory::Legal);
        facts(
            &output,
            &[
                &format!("${alias}.controller = B;"),
                &format!("${alias}.counter[\"+1/+1\"] = 1;"),
                &format!("${alias}.power = {power};"),
                "$twice.zone = A.graveyard;",
            ],
        );
    }
}

pub(crate) fn sightless_ghoul_cannot_block_even_after_undying() {
    run(
        &actions(
            GHOUL,
            "A cast \"Bilbo's Deadly Slice\" as $destroy targeting $ghoul; A attack [$attacker] at B hold; B block [$ghoul -> $attacker];",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let original = GHOUL.replace("owner = B; controller = A;", "owner = B; controller = B;");
    run(
        &actions(
            &original,
            "A attack [$attacker] at B hold; B block [$ghoul -> $attacker];",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
}

pub(crate) fn shade_pump_repeats_and_expires_at_cleanup() {
    facts(
        &run(SHADE, 1, CaseCategory::Legal),
        &["$shade.power = 2;", "$shade.toughness = 2;"],
    );
    facts(
        &run(SHADE, 2, CaseCategory::Legal),
        &[
            "$shade.power = 3;",
            "$shade.toughness = 3;",
            "$twice.power = 1;",
        ],
    );
    facts(
        &run(SHADE, usize::MAX, CaseCategory::Legal),
        &[
            "$shade.power = 1;",
            "$shade.toughness = 1;",
            "B.life = 20;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn treasure_accepts_every_color_but_requires_an_untapped_token() {
    let source = include_str!("testdata/wily-goblin-mana-review.mtg");
    for color in ["white", "blue", "black", "red", "green"] {
        let changed = source
            .replace("colored blue 1", &format!("colored {color} 1"))
            .replace("producing blue", &format!("producing {color}"));
        facts(
            &run(&changed, usize::MAX, CaseCategory::Legal),
            &["$drawn.zone = A.hand;"],
        );
    }
    let tapped = source.replace("definitions {", r#"definitions {
      card @tap { name = "Generic Treasure Tap"; types = [instant]; oracle_text = "Tap target artifact."; }
    "#);
    run(
        &actions(
            &tapped,
            "A cast $goblin; A cast @tap as $tap targeting $created_token_1; A activate $created_token_1 ability printed 1 producing blue;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
}

pub(crate) fn shade_pump_requires_black_mana_and_does_not_follow_undying() {
    let unpaid = SHADE.replace("black: 8", "blue: 8");
    run(&unpaid, 1, CaseCategory::Illegal);
    let output = run(
        &actions(
            SHADE,
            "A activate $shade ability printed 1; A activate $shade ability printed 1; A cast \"Bilbo's Deadly Slice\" as $destroy targeting $shade;",
        ),
        usize::MAX,
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$shade.power = 2;",
            "$shade.toughness = 2;",
            "$shade.counter[\"+1/+1\"] = 1;",
        ],
    );
}
