//! Recipient impact: the eight assigned cards compose existing blocker-power,
//! Toxic, Waterbend, activation-timing, Treasure, artifact-count, Aura and
//! graveyard-count modifier shapes. No production representation changes.
//! Positive/negative proofs include `foundation.combat.toxic_3`,
//! `foundation.combat.blocker_power_at_most_rejects_threshold`,
//! `foundation.mana.waterbend_activated_helpers`,
//! `foundation.effects.threshold_buff_seven`,
//! `foundation.effects.threshold_buff_six_opponent_seven` and
//! `foundation.effects.static_aura_shroud_rejects_targeting.` These tests inspect
//! initial state, payment, resolution and departure through the existing
//! compliance executor and replay. `PlayerView` admission remains unverified
//! on this worker base; these are native proofs of catalog compositions.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}

const PALADIN: &str = source!("ONE/paladin-of-predation");
const VINEBENDER: &str = source!("TLA/foggy-swamp-vinebender");
const PLUNDERERS: &str = source!("XLN/deadeye-plunderers");
const KAMAHL: &str = include_str!("testdata/sets-ODY-kamahl-s-desire-mutation.mtg");
const ABOSHAN: &str = source!("ODY/aboshan-s-desire");
const BARKRIPPER: &str = source!("JUD/anurid-barkripper");
const CALMER: &str = include_str!("testdata/nantuko-calmer-probe.mtg");
const WEREBEAR: &str = source!("ODY/werebear");

#[test]
fn fixed_blocker_power_boundaries_reject_equal_power() {
    let compiler = CasePackCompiler::new().expect("published Oracle cards");
    for source in [
        include_str!("testdata/fixed-blocker-power-1-original.mtg"),
        include_str!("testdata/fixed-blocker-power-3-original.mtg"),
    ] {
        crate::commander_foundation_tests::run_using(&compiler, source, "illegal;");
    }
}

#[test]
fn activated_destruction_can_admit_power_equal_to_its_upper_bound() {
    let compiler = CasePackCompiler::for_named_cards(&["Catacomb Crocodile"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/destroy-power-less-activated.mtg"),
        include_str!("testdata/destroy-power-less-activated.check"),
    );
}

fn run(source: &str, count: usize, rejection: Option<&str>) -> String {
    static PACKS: std::sync::OnceLock<
        std::sync::Mutex<
            std::collections::BTreeMap<crate::content::FixturePackKey, vizier_magic::CardPack>,
        >,
    > = std::sync::OnceLock::new();
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Paladin of Predation",
            "Foggy Swamp Vinebender",
            "Deadeye Plunderers",
            "Charge Through",
            "Urza's Bauble",
            "Kamahl's Desire",
            "Aboshan's Desire",
            "Anurid Barkripper",
            "Canopy Spider",
            "Nantuko Calmer",
            "Wall of Ice",
            "Werebear",
            "Charge Through",
            "Urza's Bauble",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let mut parsed = parse_input(source, "threshold-evasion-counterexample.mtg").unwrap();
    if count == 0 {
        parsed = parse_input(&actions(source, "A pass priority;"), "initial-state.mtg").unwrap();
    } else {
        parsed.actions.truncate(count);
    }
    let pack = PACKS
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .entry(crate::CasePackCompiler::fixture_key(&parsed))
        .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
        .clone();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|e| panic!("{e}\n{source}"));
    assert_eq!(
        result.report.category,
        if rejection.is_some() {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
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
    let preceding = input.actions.len() - usize::from(rejection.is_some());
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
    if let Some(diagnostic) = rejection {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert_eq!(result.report.diagnostic.as_deref(), Some(diagnostic));
        return String::new();
    }
    assert!(result.report.replay_checked);
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn remove_seventh(source: &str) -> String {
    source
        .lines()
        .filter(|line| !line.contains("as $a7 "))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn blocker_power_boundaries_and_toxic_six_are_exact() {
    for name in ["Paladin of Predation", "Foggy Swamp Vinebender"] {
        for power in [-1, 0, 1, 2, 3] {
            let source = format!(
                r#"
compliance = 3;
id = "test.blocker_power_packet";
case = "Current blocker power controls legality";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{ card @blocker {{ name = "Generic Blocker"; types = [creature]; power = {power}; toughness = 9; }} }}
state {{
  card "{name}" as $attacker {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}
  card @blocker as $blocker {{ owner = B; controller = B; zone = battlefield; }}
}}
actions {{ A attack [$attacker] at B hold; B block [$blocker -> $attacker]; }}
"#
            );
            run(
                &source,
                usize::MAX,
                (power <= 2).then_some("illegal_blocker"),
            );
        }
    }
    facts(
        &run(PALADIN, usize::MAX, None),
        &["B.life = 14;", "B.counter[\"poison\"] = 6;"],
    );
    // When both attack into creatures no player receives poison.
    let blocked = actions(
        PALADIN,
        "A attack [$blocked] at B hold; B block [$small -> $blocked];",
    );
    let output = run(&blocked, usize::MAX, None);
    facts(&output, &["B.life = 20;"]);
    assert!(!output.contains("B.counter[\"poison\"]"), "{output}");
}

pub(crate) fn waterbend_payments_repeat_and_only_work_during_your_turn() {
    facts(
        &run(VINEBENDER, usize::MAX, None),
        &[
            "$vinebender.power = 5;",
            "$vinebender.toughness = 4;",
            "$artifact.tapped = true;",
            "$creature.tapped = true;",
            "$both.tapped = true;",
        ],
    );
    // The declared mana ends with the step, so ten lands pay after the attack.
    let lands = crate::script_permanents::named("A", "Mountain", "a_mountain", 1..=10);
    let mana_only = VINEBENDER.replace("mana A = { colorless: 2 };", &lands);
    assert_ne!(mana_only, VINEBENDER);
    let repeated = actions(
        &mana_only,
        "A attack [] at B; A activate $vinebender ability printed 2; A activate $vinebender ability printed 2;",
    );
    facts(
        &run(&repeated, usize::MAX, None),
        &[
            "$vinebender.counter[\"+1/+1\"] = 2;",
            "$vinebender.power = 6;",
            "$vinebender.toughness = 5;",
        ],
    );
    let opponents_turn = mana_only
        .replace("active = A", "active = B")
        .replace("upcoming = [B, A]", "upcoming = [A, B]");
    run(&opponents_turn, usize::MAX, Some("activation_timing"));
    // Four mana and no available helpers cannot pay {5}. An artifact creature
    // is one helper, never two, even though it has both eligible card types.
    let insufficient = VINEBENDER.replace("colorless: 2", "colorless: 1");
    run(&insufficient, usize::MAX, Some("cannot_pay"));
}

pub(crate) fn threshold_counts_controller_cards_at_six_seven_and_eight() {
    facts(
        &run(BARKRIPPER, 0, None),
        &[
            "$threshold.power = 4;",
            "$threshold.toughness = 4;",
            "$below.power = 2;",
            "$below.toughness = 2;",
        ],
    );
    facts(
        &run(&remove_seventh(BARKRIPPER), 0, None),
        &["$threshold.power = 2;", "$threshold.toughness = 2;"],
    );
    let eight = BARKRIPPER.replace(
        "  card \"Annul\" as $a7",
        "  card \"Annul\" as $a8 { owner = A; zone = graveyard; }\n  card \"Annul\" as $a7",
    );
    facts(
        &run(&eight, 0, None),
        &[
            "$a8.zone = A.graveyard;",
            "$threshold.power = 4;",
            "$threshold.toughness = 4;",
        ],
    );
    facts(
        &run(CALMER, 0, None),
        &["$threshold.power = 2;", "$threshold.toughness = 3;"],
    );
    facts(
        &run(CALMER, usize::MAX, None),
        &[
            "$source.zone = A.graveyard;",
            "$target.zone = B.graveyard;",
            "$threshold.power = 3;",
            "$threshold.toughness = 4;",
        ],
    );
    facts(
        &run(WEREBEAR, 0, None),
        &["$werebear.power = 1;", "$werebear.toughness = 1;"],
    );
    facts(
        &run(WEREBEAR, usize::MAX, None),
        &[
            "$werebear.power = 4;",
            "$werebear.toughness = 4;",
            "$below.power = 1;",
            "$below.toughness = 1;",
            "$werebear.tapped = true;",
            "$spell.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
        ],
    );
}

pub(crate) fn auras_use_the_aura_controllers_threshold_and_grant_keywords() {
    facts(
        &run(KAMAHL, usize::MAX, None),
        &[
            "$host.power = 5;",
            "$host.toughness = 2;",
            "$host.zone = battlefield;",
            "$host.damage = 0;",
            "$attacker.zone = A.graveyard;",
        ],
    );
    // First strike remains below threshold; only the +3/+0 is conditional.
    let below = remove_seventh(KAMAHL).replace(
        "card \"Dutiful Servants\" as $attacker { owner = A;",
        "card \"Balduvian Bears\" as $attacker { owner = B;",
    );
    facts(
        &run(&below, usize::MAX, None),
        &[
            "$host.power = 2;",
            "$host.toughness = 2;",
            "$host.zone = battlefield;",
            "$host.damage = 0;",
            "$attacker.zone = B.graveyard;",
        ],
    );
    let host_threshold = KAMAHL.replace(
        "owner = A; controller = A; zone = graveyard",
        "owner = B; controller = B; zone = graveyard",
    );
    facts(
        &run(&host_threshold, 1, None),
        &["$host.power = 2;", "$host.toughness = 2;"],
    );
    run(ABOSHAN, usize::MAX, Some("no_legal_targets"));
    // The same payable spell with a valid creature target succeeds at six.
    facts(
        &run(&remove_seventh(ABOSHAN), usize::MAX, None),
        &["$host.zone = B.graveyard;", "$aura.zone = A.graveyard;"],
    );
    let flying = ABOSHAN.replace("owner = B; controller = B; zone = battlefield", "owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn")
        .replace("  mana A =", "  card \"Wall of Ice\" as $blocker { owner = B; controller = B; zone = battlefield; }\n  mana A =");
    for source in [flying.clone(), remove_seventh(&flying)] {
        let ground_block = actions(
            &source,
            "A cast $aura targeting $host hold; A pass priority; B pass priority; A attack [$host] at B hold; B block [$blocker -> $host];",
        );
        run(&ground_block, usize::MAX, Some("illegal_blocker"));
        let reach = ground_block.replace("Wall of Ice", "Canopy Spider");
        facts(
            &run(&reach, usize::MAX, None),
            &["$blocker.damage = 2;", "$host.damage = 1;"],
        );
    }
}

pub(crate) fn treasure_entry_and_departure_update_each_controlled_plunderer() {
    let twins = PLUNDERERS.replace(
        "  card \"Urza's Bauble\" as $your_artifact",
        "  card \"Deadeye Plunderers\" as $twin { owner = B; controller = A; zone = battlefield; }\n  card \"Urza's Bauble\" as $your_artifact",
    );
    for (count, power) in [(1, 4), (usize::MAX, 5)] {
        let output = run(&twins, count, None);
        for alias in ["plunderers", "twin"] {
            facts(
                &output,
                &[
                    &format!("${alias}.power = {power};"),
                    &format!("${alias}.toughness = {power};"),
                ],
            );
        }
    }
    facts(
        &run(&twins, usize::MAX, None),
        &[
            "$treasure.zone = battlefield;",
            "$treasure.card_types = [\"Artifact\"];",
            "$treasure.subtypes = [\"Treasure\"];",
            "$spell.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
        ],
    );
}

pub(crate) fn repeated_treasure_entries_update_power_and_toughness() {
    for (count, power) in [(2, 5), (3, 6)] {
        facts(
            &run(PLUNDERERS, count, None),
            &[
                &format!("$plunderers.power = {power};"),
                &format!("$plunderers.toughness = {power};"),
            ],
        );
    }
}

pub(crate) fn calmer_requires_green_tap_sacrifice_and_an_enchantment_target() {
    let wrong_type = CALMER.replace("Seal of Cleansing", "Urza's Bauble");
    run(&wrong_type, 1, Some("no_legal_targets"));
    let tapped = CALMER.replace(
        "controlled_since = before_current_turn;",
        "controlled_since = before_current_turn; tapped = true;",
    );
    run(&tapped, 1, Some("cannot_pay"));
    let fresh = CALMER
        .replacen(
            "owner = A; controller = A; zone = battlefield;",
            "owner = A; controller = A; zone = hand;",
            1,
        )
        .replace("green: 1", "green: 3, colorless: 2");
    let fresh = actions(
        &fresh,
        "A cast $source; A activate $source ability printed 1 targeting $target;",
    );
    run(&fresh, usize::MAX, Some("cannot_pay"));
    let no_green = CALMER.replace("green: 1", "colorless: 1");
    run(&no_green, 1, Some("cannot_pay"));
}
