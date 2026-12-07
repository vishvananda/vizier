//! Recipient impact: these cards compose existing Oracle regeneration, target,
//! tap, sacrifice, discard, mana payment and temporary keyword shapes. Owners:
//! `compiler_activated` and `compiler_activated_regeneration` in the compiler,
//! typed contracts in vizier-rules, regeneration and combat in vizier-magic,
//! and issued actions in vizier-compliance. Positive proof: the eight assigned
//! set cases. Negative targets, costs, repeat activations and swampwalk proof:
//! `targets_costs_and_shields` and `swampwalk_and_cleanup` below. Paired foundation
//! proof includes `regeneration_replaces_destruction`, `regeneration_shield_expires`,
//! `regeneration_shields_are_one_shot` and `swampwalk_rejects_colorless_reach_blocker`.
//! Initial, payment, discard, sacrifice, resolution and cleanup boundaries are
//! exercised natively. Recipient support remains unverified without an exact
//! source-bound report from the unified integration checkout.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const METALLURGEON: &str = include_str!("testdata/sets-ALA-metallurgeon-mutation.mtg");
const MENDER: &str = include_str!("testdata/sets-MRD-loxodon-mender-mutation.mtg");
const TROLL: &str = include_str!("testdata/sets-MIR-jungle-troll-mutation.mtg");
const POULTICE: &str = include_str!("testdata/sets-LRW-herbal-poultice-mutation.mtg");
const BAG: &str = include_str!("testdata/sets-EXO-medicine-bag-mutation.mtg");
const BONES: &str = include_str!("testdata/restless-bones-probe.mtg");
const SHAMAN: &str = include_str!("testdata/sets-LRW-black-poplar-shaman-mutation.mtg");
const REGENERATE: &str = include_str!("testdata/sets-M10-regenerate-mutation.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool) -> (ExecutedFixture, String) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Metallurgeon",
            "Loxodon Mender",
            "Jungle Troll",
            "Herbal Poultice",
            "Medicine Bag",
            "Restless Bones",
            "Black Poplar Shaman",
            "Indomitable Ancients",
            "Regenerate",
            "Balduvian Bears",
            "Grizzly Bears",
            "Sliver Construct",
            "Urza's Bauble",
            "Dark Ritual",
            "Murder",
            "Shatter",
            "Smelt",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "artifact-regeneration-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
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
    let accepted = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..accepted]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                ActionResult::Committed | ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            ActionResult::Rejected
        );
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
    }
    let facts = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    result.fixture.objects = crate::observe::live_aliases(&result.fixture.engine, &result.lineages);
    (result, facts)
}

fn facts(source: &str, expected: &[&str]) {
    let (_, output) = run(source, true);
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

pub(crate) fn targets_costs_and_shields() {
    artifact_targets_and_tap_costs();
    self_regeneration_and_shields();
    creature_targets_and_additional_costs();
}

fn artifact_targets_and_tap_costs() {
    // A shield does not tap or heal until it replaces destruction.
    facts(
        &actions(
            MENDER,
            "A activate $mender ability printed 1 targeting $artifact;",
        ),
        &["$artifact.tapped = false;", "$artifact.damage = 1;"],
    );
    // Artifact targeting admits a noncreature, and rejects an ordinary creature.
    for (source, alias) in [(METALLURGEON, "metallurgeon"), (MENDER, "mender")] {
        let artifact = if alias == "metallurgeon" {
            "Urza's Bauble"
        } else {
            "Sliver Construct"
        };
        let anchor = format!("card \"{artifact}\" as $artifact");
        assert!(source.contains(&anchor), "printed artifact anchor");
        let nonartifact = source.replace(&anchor, "card \"Grizzly Bears\" as $artifact");
        run(
            &actions(
                &nonartifact,
                &format!("A activate ${alias} ability printed 1 targeting $artifact;"),
            ),
            false,
        );
        run(
            &actions(
                &source.replace("white: 1", "white: 0"),
                &format!("A activate ${alias} ability printed 1 targeting $artifact;"),
            ),
            false,
        );
        let generic = if alias == "metallurgeon" { 1 } else { 5 };
        let fresh = source
            .replace(
                "owner = A; controller = A; zone = battlefield;",
                "owner = A; zone = hand;",
            )
            .replace("controlled_since = before_current_turn;", "")
            .replace("white: 1", &format!("white: 2, colorless: {generic}"));
        run(
            &actions(
                &fresh,
                &format!(
                    "A cast ${alias}; A activate ${alias} ability printed 1 targeting $artifact;"
                ),
            ),
            false,
        );
        run(
            &actions(
                &source.replace("white: 1", "white: 2"),
                &format!(
                    "A activate ${alias} ability printed 1 targeting $artifact; A activate ${alias} ability printed 1 targeting $artifact;"
                ),
            ),
            false,
        );
    }
    facts(
        &MENDER
            .replace(
                "card \"Sliver Construct\" as $artifact",
                "card \"Urza's Bauble\" as $artifact",
            )
            .replace("damage = 1;", ""),
        &["$artifact.zone = battlefield;", "$artifact.tapped = true;"],
    );
}

fn self_regeneration_and_shields() {
    run(
        &actions(
            &SHAMAN.replace("card \"Indomitable Ancients\"", "card \"Grizzly Bears\""),
            "A activate $shaman ability printed 1 targeting $treefolk;",
        ),
        false,
    );
    run(
        &actions(
            &SHAMAN.replace("black: 3", "black: 0"),
            "A activate $shaman ability printed 1 targeting $treefolk;",
        ),
        false,
    );
    // No tap cost: the Shaman can regenerate itself twice while newly controlled.
    let repeat = SHAMAN
        .replace(
            "owner = A; controller = A; zone = battlefield;",
            "owner = A; zone = hand;",
        )
        .replace("controlled_since = before_current_turn;", "")
        .replace("black: 3, colorless: 3", "black: 9, colorless: 9");
    facts(
        &actions(
            &repeat,
            "A cast $shaman; A activate $shaman ability printed 1 targeting $shaman; A activate $shaman ability printed 1 targeting $shaman; A cast \"Murder\" as $first targeting $shaman; A choose for $shaman choice 0 = 1; A cast \"Murder\" as $second targeting $shaman;",
        ),
        &["$shaman.zone = battlefield;"],
    );
    facts(
        &actions(
            &repeat,
            "A cast $shaman; A activate $shaman ability printed 1 targeting $shaman; A activate $shaman ability printed 1 targeting $shaman; A cast \"Murder\" as $first targeting $shaman; A choose for $shaman choice 0 = 1; A cast \"Murder\" as $second targeting $shaman; A cast \"Murder\" as $third targeting $shaman;",
        ),
        &["$shaman.zone = A.graveyard;"],
    );
    for ability in [1, 2] {
        let body = format!("A activate $red_troll ability printed {ability};");
        let insufficient = if ability == 1 {
            "red: 0, green: 1"
        } else {
            "red: 1, green: 0"
        };
        run(
            &actions(&TROLL.replace("red: 1, green: 1", insufficient), &body),
            false,
        );
        let fresh = TROLL
            .replacen(
                "owner = A; controller = A; zone = battlefield;",
                "owner = A; zone = hand;",
                1,
            )
            .replace("controlled_since = before_current_turn;", "")
            .replace("red: 1, green: 1", "red: 2, green: 2");
        facts(
            &actions(
                &fresh,
                &format!(
                    "A cast $red_troll; {body} A cast \"Murder\" as $destroy targeting $red_troll;"
                ),
            ),
            &[
                "$red_troll.zone = battlefield;",
                "$green_troll.tapped = false;",
            ],
        );
    }
}

fn creature_targets_and_additional_costs() {
    for (source, creature, mana, insufficient_mana, body) in [
        (
            POULTICE,
            "Balduvian Bears",
            "colorless: 4, black: 2",
            "colorless: 2",
            "A activate $poultice ability printed 1 targeting $creature;",
        ),
        (
            BAG,
            "Balduvian Bears",
            "colorless: 2, black: 2",
            "colorless: 0",
            "A activate $bag ability printed 1 choosing { target_group 1 = [$creature]; discard = $discarded; };",
        ),
        (
            REGENERATE,
            "Grizzly Bears",
            "green: 1, colorless: 2, black: 2",
            "colorless: 2, black: 2",
            "A cast $regenerate as $spell targeting $creature;",
        ),
    ] {
        let wrong_target = source.replace(
            &format!("card \"{creature}\" as $creature"),
            "card \"Swamp\" as $creature",
        );
        run(&actions(&wrong_target, body), false);
        let insufficient = source.replace(mana, insufficient_mana);
        run(&actions(&insufficient, body), false);
    }
    run(
        &actions(
            &BAG.replace("zone = hand;", "zone = graveyard;"),
            "A activate $bag ability printed 1 choosing { target_group 1 = [$creature]; discard = $discarded; };",
        ),
        false,
    );
    let second = "A activate $bag ability printed 1 choosing { target_group 1 = [$creature]; discard = $discarded; };";
    run(&actions(BAG, &format!("{second} {second}")), false);
    // Check the discard and tap costs along with the resolved shield.
    facts(
        BAG,
        &["$bag.tapped = true;", "$discarded.zone = A.graveyard;"],
    );
    facts(
        POULTICE,
        &[
            "$poultice.zone = A.graveyard;",
            "$creature.zone = battlefield;",
        ],
    );
}

fn keyword(result: &ExecutedFixture, expected: bool) {
    let engine = &result.fixture.engine;
    let keyword = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Swampwalk")
        .unwrap();
    let current = engine
        .current_characteristics(result.fixture.objects["walker"])
        .unwrap();
    assert_eq!(current.keywords.contains(&keyword), expected);
}

pub(crate) fn swampwalk_and_cleanup() {
    let (result, _) = run(BONES, true);
    keyword(&result, true);
    let combat = format!(
        "{} A attack [$walker] at B hold; B block [$blocker -> $walker];",
        BONES
            .split_once("actions {")
            .unwrap()
            .1
            .trim_end()
            .trim_end_matches('}')
    );
    let (result, _) = run(&actions(BONES, &combat), false);
    assert_eq!(result.report.diagnostic.as_deref(), Some("illegal_blocker"));
    // A matching land controlled by the attacker does not prevent blocks.
    let own_swamp = BONES.replace(
        "owner = B; controller = B; zone = battlefield; }\n  mana",
        "owner = A; controller = A; zone = battlefield; }\n  mana",
    );
    run(&actions(&own_swamp, &combat), true);
    run(
        &actions(
            &BONES.replace(
                "card \"Swamp\" as $swamp",
                "card \"Balduvian Bears\" as $swamp",
            ),
            &combat,
        ),
        true,
    );
    run(
        &actions(
            &BONES.replace("black: 4, colorless: 5", "black: 0, colorless: 5"),
            "A activate $bones ability printed 1 targeting $walker;",
        ),
        false,
    );
    run(
        &actions(
            BONES,
            "A activate $bones ability printed 1 targeting $swamp;",
        ),
        false,
    );
    run(
        &actions(
            BONES,
            "A activate $bones ability printed 1 targeting $walker; A activate $bones ability printed 1 targeting $walker;",
        ),
        false,
    );
    // Granting swampwalk taps its source, but the second activation has no tap cost.
    facts(
        BONES,
        &["$bones.zone = battlefield;", "$bones.tapped = true;"],
    );
    let ending = BONES.replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }");
    let (result, _) = run(
        &actions(
            &ending,
            "A activate $bones ability printed 1 targeting $walker; A activate $bones ability printed 2; A pass priority; B pass priority;",
        ),
        true,
    );
    keyword(&result, false);
    facts(
        &actions(
            &ending,
            "A activate $bones ability printed 1 targeting $walker; A activate $bones ability printed 2; A pass priority; B pass priority; B activate $swamp ability printed 1; B cast \"Dark Ritual\" as $ritual; B cast \"Murder\" as $destroy targeting $bones;",
        ),
        &["$bones.zone = A.graveyard;"],
    );
}
