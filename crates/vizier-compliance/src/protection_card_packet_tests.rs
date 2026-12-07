//! Exercise every protection rule with the assigned canonical Oracle cards.
//! These cards reuse `compiler_combat_protection` and `vizier-magic/game/protection`.
//! Positive and negative proofs are protection-allows-nonmatching-color-blocker,
//! protection-rejects-matching-color-blocker and the four protection effects
//! foundation cases below. No representation or continuation is added.
//! Recipient support
//! is unverified on this pre-handoff base; these tests prove native behavior.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const TARGET: &str = include_str!("testdata/protection-target-review.mtg");
const DAMAGE: &str = include_str!("testdata/protection-matching-damage-original.mtg");
const AURA: &str = include_str!("testdata/protection-removes-aura-review.mtg");
const EQUIPMENT: &str = include_str!("testdata/protection-detaches-equipment-review.mtg");
const BLOCK: &str = include_str!("testdata/protection-blocker-matching-review.mtg");
const ALLOWED_BLOCK: &str = include_str!("testdata/protection-blocker-nonmatching-review.mtg");

fn catalog_case(template: &str, name: &str, color: &str, subject: &str) -> String {
    // White remains a nonmatching control for every assigned protection color.
    template
        .replace("blue", "white")
        .replace(" red", &format!(" {color}"))
        .replace("[red", &format!("[{color}"))
        .replace("red:", &format!("{color}:"))
        .replace(
            &format!("card @{subject} as"),
            &format!("card \"{name}\" as"),
        )
}

fn verify(compiler: &CasePackCompiler, name: &str, color: &str, power: u32, toughness: u32) {
    let cases = [
        (TARGET, "protected", color, false, Vec::new()),
        (
            TARGET,
            "protected",
            "white",
            true,
            vec![
                if toughness == 1 {
                    "$protected.zone = B.graveyard;"
                } else {
                    "$protected.damage = 1;"
                }
                .to_owned(),
            ],
        ),
        (
            DAMAGE,
            "protected",
            color,
            true,
            vec![
                "$protected.damage = 0;".to_owned(),
                "$protected.zone = battlefield;".to_owned(),
                "$unprotected.damage = 2;".to_owned(),
                "A.life = 18;".to_owned(),
                "B.life = 18;".to_owned(),
            ],
        ),
        (
            AURA,
            "protected",
            color,
            true,
            vec![
                "$aura.zone = A.graveyard;".to_owned(),
                format!("$protected.power = {power};"),
                format!("$protected.toughness = {toughness};"),
            ],
        ),
        (
            EQUIPMENT,
            "protected",
            color,
            true,
            vec![
                format!("$protected.power = {};", power + 2),
                format!("$protected.toughness = {toughness};"),
                "$equipment.zone = battlefield;".to_owned(),
                "$control_equipment.zone = battlefield;".to_owned(),
                "$entering_equipment.zone = battlefield;".to_owned(),
            ],
        ),
        (BLOCK, "attacker", color, false, Vec::new()),
        (ALLOWED_BLOCK, "attacker", "white", true, Vec::new()),
    ];
    for (template, subject, source_color, legal, facts) in cases {
        let source = catalog_case(template, name, source_color, subject);
        let parsed = parse_input(&source, "protection-card.mtg").expect("parse");
        let pack = compiler.compile_fixture(&parsed).expect("compile");
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let fixture = build_fixture(&input, pack).expect("fixture");
        let result = execute_fixture(fixture, &input).expect("execute");
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{name}: {source}"
        );
        assert!(
            result.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| outcome.result() == ActionResult::Committed),
            "{name}: {:?}",
            result.report
        );
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{name}: {source}\n{:?}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            if legal {
                ActionResult::Committed
            } else {
                ActionResult::Rejected
            }
        );
        if legal {
            assert!(result.report.replay_checked);
            let output = serialize_observation(&observe(&result, &input).expect("observe"))
                .expect("serialize");
            for fact in facts {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{name}: {fact}\n{output}"
                );
            }
        }
    }
}

pub(crate) fn canonical_cards_obey_every_protection_rule() {
    let cards = [
        ("Guma", "blue", 2, 2),
        ("Oraxid", "red", 2, 3),
        ("Yavimaya Barbarian", "blue", 2, 2),
        ("Llanowar Knight", "black", 2, 2),
        ("Death Speakers", "black", 1, 1),
        ("Scalebane's Elite", "black", 4, 4),
    ];
    let mut names = cards
        .iter()
        .map(|(name, _, _, _)| *name)
        .collect::<Vec<_>>();
    names.extend(["Mountain", "Island", "Swamp", "Plains", "Forest"]);
    let compiler = CasePackCompiler::for_named_cards(&names).expect("canonical Oracle cards");
    for (name, color, power, toughness) in cards {
        verify(&compiler, name, color, power, toughness);
    }
}

struct Card {
    name: &'static str,
    color: &'static str,
    source: &'static str,
    expected: &'static str,
}

macro_rules! card {
    ($name:literal, $color:literal, $path:literal) => {
        Card {
            name: $name,
            color: $color,
            source: include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            expected: include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        }
    };
}

const CARDS: [Card; 8] = [
    card!("Vulshok Refugee", "red", "NPH/vulshok-refugee"),
    card!("Galina's Knight", "red", "INV/galina-s-knight"),
    card!("Vodalian Zombie", "green", "INV/vodalian-zombie"),
    card!("Karoo Meerkat", "blue", "MIR/karoo-meerkat"),
    card!("Shivan Zombie", "white", "INV/shivan-zombie"),
    card!("Zombie Outlander", "green", "CON/zombie-outlander"),
    card!("Dunerider Outlaw", "green", "PLC/dunerider-outlaw"),
    card!("Goblin Piledriver", "blue", "ONS/goblin-piledriver"),
];

fn run(source: &str, legal: bool) -> String {
    let compiler = CasePackCompiler::new().expect("published Oracle cards");
    let parsed = parse_input(source, "protection-counterexample.mtg").expect("parse");
    let pack = compiler.compile_fixture(&parsed).expect("compile");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let result = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input)
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
    let preceding = input.actions.len() - usize::from(!legal);
    assert_eq!(
        result.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{:?}\n{source}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    assert!(result.report.outcomes[..preceding].iter().all(|outcome| {
        matches!(
            outcome.result(),
            ActionResult::Committed | ActionResult::Suspended
        )
    }));
    if legal {
        assert!(result.report.replay_checked);
        serialize_observation(&observe(&result, &input).expect("observe")).expect("facts")
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
        assert!(
            matches!(
                result.report.diagnostic.as_deref(),
                Some(
                    "illegal_target_decision"
                        | "illegal_blocker"
                        | "illegal_target"
                        | "no_legal_targets"
                )
            ),
            "{:?}",
            result.report
        );
        String::new()
    }
}

#[test]
fn canonical_protection_and_trigger_compositions() {
    for card in &CARDS {
        let output = run(card.source, true);
        for fact in card
            .expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            let matches = if let Some(path) = fact.strip_suffix(" = absent;") {
                !output
                    .lines()
                    .any(|line| line.starts_with(&format!("{path} =")))
            } else {
                output.lines().any(|line| line == fact)
            };
            assert!(matches, "{}: missing {fact}\n{output}", card.name);
        }
    }
    let card = &CARDS[7];
    let source = card.source.replace(
        "  A pass priority; B pass priority;\n  A pass priority; B pass priority;\n  A cast \"Bilbo's Deadly Slice\" as $removal targeting $goblin hold;\n  A pass priority; B pass priority;",
        "  A cast \"Bilbo's Deadly Slice\" as $removal targeting $goblin hold;\n  A pass priority; B pass priority;\n  A pass priority; B pass priority;\n  A pass priority; B pass priority;",
    );
    assert_ne!(source, card.source);
    let output = run(&source, true);
    for fact in [
        "B.life = 15;",
        "$blocker.zone = battlefield;",
        "$first.power = 1;",
    ] {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

fn counterexample(card: &Card, color: &str, action: &str) -> String {
    let header = card
        .source
        .split_once("definitions {")
        .or_else(|| card.source.split_once("state {"))
        .expect("header")
        .0;
    let name = card.name;
    format!(
        r#"{header}
definitions {{
  card @spell {{ name = "Generic Colored Removal"; colors = [{color}]; types = [instant]; oracle_text = "Destroy target creature."; }}
  card @damage {{ name = "Generic Colored Damage"; colors = [{color}]; types = [instant]; abilities {{ spell deal_damage target 1; }} }}
  card @blocker {{ name = "Generic Colored Blocker"; colors = [{color}]; types = [creature]; power = 0; toughness = 10; }}
  card @aura {{ name = "Generic Colored Aura"; colors = [{color}]; types = [enchantment]; subtypes = [aura]; oracle_text = "Enchant creature\nEnchanted creature gets +1/+1."; }}
  card @equipment {{ name = "Generic Colored Equipment"; colors = [{color}]; types = [artifact]; subtypes = [equipment]; oracle_text = "Equip {{0}}"; }}
}}
state {{
  card "{name}" as $subject {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}
  card @blocker as $blocker {{ owner = B; controller = B; zone = battlefield; }}
  card @equipment as $equipment {{ owner = A; controller = A; zone = battlefield; }}
}}
actions {{ {action} }}
"#
    )
}

#[test]
fn catalog_protection_rejects_matching_sources_only() {
    for card in &CARDS {
        for action in [
            "A cast @spell as $spell targeting $subject;",
            "A attack [$subject] at B hold; B block [$blocker -> $subject];",
            "A cast @aura as $aura targeting $subject;",
            "A activate $equipment ability printed 1 targeting $subject;",
        ] {
            run(&counterexample(card, card.color, action), false);
            let other = if card.color == "white" {
                "black"
            } else {
                "white"
            };
            run(&counterexample(card, other, action), true);
        }
        let other = if card.color == "white" {
            "black"
        } else {
            "white"
        };
        let output = run(
            &counterexample(card, other, "A cast @damage as $damage targeting $subject;"),
            true,
        );
        let fact = if matches!(card.name, "Karoo Meerkat" | "Dunerider Outlaw") {
            "$subject.zone = A.graveyard;"
        } else {
            "$subject.damage = 1;"
        };
        assert!(
            output.lines().any(|line| line == fact),
            "{}: missing {fact}\n{output}",
            card.name
        );
    }
}

#[test]
fn sphinx_fight_damage_respects_source_color_and_lifelink() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Sphinx of the Steel Wind", "Ghirapur Osprey"])
            .unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/sphinx-steel-wind-fight-original.mtg"),
        include_str!("testdata/sphinx-steel-wind-fight-original.check"),
    );
}

#[test]
fn unpreventable_damage_after_creature_redirection_replays_through_both_paths() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "unpreventable-redirection-creature-original",
        include_bytes!("testdata/unpreventable-redirection-creature-original.mtg"),
        include_str!("testdata/unpreventable-redirection-creature-original.check"),
    )]);
}

#[test]
fn unprinted_aura_prevents_targeted_artifact_source_damage_through_both_paths() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "attached-artifact-source-prevention-original",
        include_bytes!("testdata/attached-artifact-source-prevention-original.mtg"),
        include_str!("testdata/attached-artifact-source-prevention-original.check"),
    )]);
}

#[test]
fn unblocked_combat_prevention_original_witnesses_replay_through_both_paths() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "forcefield-zero-self-pump-original",
            include_bytes!("testdata/forcefield-zero-self-pump-original.mtg"),
            include_str!("testdata/forcefield-zero-self-pump-original.check"),
        ),
        (
            "forcefield-combat-noncombat-original",
            include_bytes!("testdata/forcefield-combat-noncombat-original.mtg"),
            include_str!("testdata/forcefield-combat-noncombat-original.check"),
        ),
    ]);
}
