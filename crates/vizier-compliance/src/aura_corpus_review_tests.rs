//! Recipient impact: these eight cards compose existing attachment selectors,
//! control/characteristic layers, granted triggers, cycling and disturb. The
//! only production change is death-event wording in the rules-text renderer.
//! The canonical set cases and the counterexamples below cover both execution
//! paths at casting, payment, upkeep, combat, death and attachment departure.
//! Existing owners are `vizier-content-magic` static contributions and trigger programs,
//! Magic's attachment/casting runtime, and `trigger_source_death_render` for text.
//! Positive proof: `foundation.turn.upkeep_life_loss_controller_not_owner`,
//! `foundation.turn.cumulative_upkeep_generic_mana`,
//! `foundation.effects.attached_island_mana`, `foundation.effects.dies_draw_controller`,
//! and `foundation.casting.disturb_aura`.
//! Negative proof: `foundation.effects.attached_creature_lock_rejects_attack`,
//! `foundation.effects.attached_creature_lock_rejects_block`,
//! `foundation.effects.attached_creature_lock_rejects_activation`,
//! `foundation.turn.upkeep_life_loss_other_upkeep` and
//! `foundation.casting.disturb_countered`.
//! Local `PlayerView` execution round-trips both recipients; unified integration
//! admission and independent recipient-root certification remain unverified.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const PILLORY: &str = include_str!("testdata/pillory-of-the-sleepless-probe.mtg");
const HARNESS: &str = include_str!("testdata/mind-harness-probe.mtg");
const TOWER: &str = include_str!("testdata/trapped-in-the-tower-probe.mtg");
const MIRAGE: &str = source!("USG/lingering-mirage");
const CLAIM: &str = include_str!("testdata/lay-claim-probe.mtg");
const SCARRING: &str = include_str!("testdata/infernal-scarring-probe.mtg");
const ANIMATION: &str = include_str!("testdata/mightstone-s-animation-probe.mtg");
const CATGEIST: &str = include_str!("testdata/mischievous-catgeist-catlike-curiosity-probe.mtg");

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, legal: bool, expected: &str) {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let names = [
        "Pillory of the Sleepless",
        "Balduvian Bears",
        "Ancient Crab",
        "Canyon Minotaur",
        "Disenchant",
        "Demystify",
        "Counterspell",
        "Mind Harness",
        "Trapped in the Tower",
        "Lingering Mirage",
        "Lay Claim",
        "Infernal Scarring",
        "Mightstone's Animation",
        "Short Sword",
        "Mischievous Catgeist // Catlike Curiosity",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ];
    let compiler = COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(&names).unwrap());
    let parsed = parse_input(source, "aura-corpus-review.mtg").unwrap();
    let names = names.map(str::to_owned);
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &names)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut native_facts = None;
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path);
        let result = match executed {
            Ok(result) => result,
            Err(error) if !legal && path == ExecutionPath::PlayerView => {
                // Recipient refusal can occur before an invalid native action
                // can bind an issued handle. Other coverage errors still fail.
                assert_eq!(
                    error.kind(),
                    crate::ComplianceErrorKind::RecipientRejected,
                    "{error}"
                );
                continue;
            }
            Err(error) => panic!("{path:?}: {error}\n{source}"),
        };
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {:?}",
            result.report
        );
        let committed = input.actions.len() - usize::from(!legal);
        assert!(
            result.report.outcomes[..committed]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{path:?}: {:?}",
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
        let actual = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
        for fact in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                actual.lines().any(|line| line == fact),
                "{path:?}: missing {fact}\n{actual}"
            );
        }
        if let Some(native) = &native_facts {
            assert_eq!(&actual, native, "recipient observation");
        } else {
            native_facts = Some(actual);
        }
    }
}

pub(crate) fn upkeep_auras_obey_controller_and_cumulative_payment() {
    run(
        PILLORY,
        true,
        include_str!("testdata/pillory-of-the-sleepless-probe.check"),
    );
    let own_host = PILLORY.replace("owner = A; controller = B;", "owner = A; controller = A;");
    run(&own_host, true, "A.life = 20;\nB.life = 20;");
    run(
        HARNESS,
        true,
        include_str!("testdata/mind-harness-probe.check"),
    );
}

pub(crate) fn harness_enchant_colors_and_declined_upkeep_are_exact() {
    let source = HARNESS.replace(
        "card \"Balduvian Bears\" as $host",
        "card \"Ancient Crab\" as $host",
    );
    run(
        &actions(&source, "A cast $aura targeting $host;"),
        false,
        "",
    );
    let source = HARNESS.replace(
        "card \"Balduvian Bears\" as $host",
        "card \"Canyon Minotaur\" as $host",
    );
    let source = actions(&source, "A cast $aura targeting $host;");
    run(&source, true, "$host.controller = A;");
    let source = actions(
        HARNESS,
        "A cast $aura targeting $host;\nA attack [] at B;\nB attack [] at A;\nB pass priority;\nA pass priority;\nB pass priority;\nA pass priority;\nA pass priority;\nB pass priority;\nA payment cancel;",
    );
    run(
        &source,
        true,
        "$aura.zone = A.graveyard;\n$host.controller = B;",
    );
}

pub(crate) fn pillory_rejects_attack_and_block_only_while_attached() {
    let source = PILLORY
        .replace("phase = postcombat_main", "phase = precombat_main")
        .replace("owner = A; controller = B;", "owner = A; controller = A;");
    run(
        &actions(
            &source,
            "A cast $pillory targeting $host;\nA attack [$host] at B;",
        ),
        false,
        "",
    );
    let source = PILLORY
        .replace("phase = postcombat_main", "phase = precombat_main")
        .replace(
            "state {",
            "state {\n  card \"Balduvian Bears\" as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }",
        );
    run(
        &actions(
            &source,
            "A cast $pillory targeting $host;\nA attack [$attacker] at B hold;\nB block [$host -> $attacker];",
        ),
        false,
        "",
    );
    let source = source.replace(
        "mana A = { colorless: 1, white: 1, black: 1 };",
        "mana A = { colorless: 2, white: 2, black: 1 };",
    );
    run(
        &actions(
            &source,
            "A cast $pillory targeting $host;\nA cast \"Disenchant\" as $remove targeting $pillory;\nA attack [$attacker] at B hold;\nB block [$host -> $attacker];",
        ),
        true,
        "B.life = 20;\n$pillory.zone = A.graveyard;",
    );
}

pub(crate) fn tower_restricts_combat_and_all_activated_abilities() {
    run(
        TOWER,
        true,
        include_str!("testdata/trapped-in-the-tower-probe.check"),
    );
    for denied in [
        "A attack [$host] at B;",
        "A activate $host ability printed 1;",
        "A activate $host ability printed 2;",
    ] {
        run(
            &actions(TOWER, &format!("A cast $aura targeting $host;\n{denied}")),
            false,
            "",
        );
    }
    let flyer = TOWER.replace(
        "oracle_text = \"{0}: This creature gets +1/+1 until end of turn.\\n{T}: Add {G}.\";",
        "oracle_text = \"Flying\\n{0}: This creature gets +1/+1 until end of turn.\\n{T}: Add {G}.\";",
    );
    run(&actions(&flyer, "A cast $aura targeting $host;"), false, "");
    let block = TOWER.replace("owner = A; controller = A;", "owner = B; controller = B;")
        .replace("definitions {", "definitions {\n card @attacker { name = \"Tower Attacker\"; types = [creature]; power = 1; toughness = 4; }")
        .replace("state {", "state {\n card @attacker as $attacker { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &block,
            "A cast $aura targeting $host;\nA attack [$attacker] at B hold;\nB block [$host -> $attacker];",
        ),
        false,
        "",
    );
}

pub(crate) fn cycling_auras_change_only_their_current_hosts() {
    run(
        MIRAGE,
        true,
        include_str!("../../../compliance/cases/sets/USG/lingering-mirage.check"),
    );
    run(CLAIM, true, include_str!("testdata/lay-claim-probe.check"));
    let source = CLAIM.replace("definitions {", "definitions {\n card @remove { name = \"Claim Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }");
    run(
        &actions(
            &source,
            "A cast $aura targeting $permanent;\nA cast @remove as $remove targeting $aura;",
        ),
        true,
        "$permanent.controller = B;\n$aura.zone = A.graveyard;",
    );
    let source = include_str!("testdata/lingering-mirage-forest-ability.mtg").replace("definitions {", "definitions {\n card @remove { name = \"Mirage Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }");
    run(
        &actions(
            &source,
            "A cast $aura targeting $land;\nA cast @remove as $remove targeting $aura;\nA pass priority;\nB activate $land ability printed 1;",
        ),
        true,
        "$land.subtypes = [\"Forest\"];\nB.life = 21;",
    );
}

pub(crate) fn attached_grants_use_creature_controller_and_existing_characteristics() {
    run(
        SCARRING,
        true,
        include_str!("testdata/infernal-scarring-probe.check"),
    );
    run(
        ANIMATION,
        true,
        include_str!("testdata/mightstone-s-animation-probe.check"),
    );
    let source = ANIMATION.replace(
        "types = [artifact]; subtypes = [equipment];",
        "types = [artifact, creature]; subtypes = [equipment]; power = 2; toughness = 7;",
    );
    run(
        &source,
        true,
        "$artifact.card_types = [\"Artifact\", \"Creature\"];\n$artifact.power = 4;\n$artifact.toughness = 4;",
    );
}

pub(crate) fn disturbed_aura_draws_for_host_controller_and_exiles_when_countered() {
    run(
        CATGEIST,
        true,
        include_str!("testdata/mischievous-catgeist-catlike-curiosity-probe.check"),
    );
    let source = CATGEIST.replace("state {", "state { mana B = { blue: 2 };");
    run(
        &actions(
            &source,
            "A cast $back face back targeting $host hold;\nA pass priority;\nB cast \"Counterspell\" as $counter targeting $back;",
        ),
        true,
        "$back.zone = exile;\n$host.zone = battlefield;\n$draw_one.zone = A.library;\n$draw_two.zone = A.library;",
    );
}

pub(crate) fn repeated_upkeep_requires_mana_for_every_age_counter() {
    // The second upkeep costs two. One Mountain cannot pay it.
    let second =
        "card \"Mountain\" as $a_mountain_2 { owner = A; controller = A; zone = battlefield; }";
    assert!(HARNESS.contains(second));
    run(&HARNESS.replace(second, ""), false, "");
}

pub(crate) fn declining_second_upkeep_restores_the_original_controller() {
    let (prefix, suffix) = HARNESS.rsplit_once("A payment auto;").unwrap();
    let decline_second = format!("{prefix}A payment cancel;{suffix}");
    run(
        &decline_second,
        true,
        "$aura.zone = A.graveyard;\n$host.controller = B;",
    );
}

pub(crate) fn aura_departure_restores_characteristics_and_removes_granted_trigger() {
    let source = SCARRING
        .replace("colorless: 3, black: 4", "colorless: 3, black: 4, white: 1")
        .replace(
            "  A cast \"Bilbo's Deadly Slice\"",
            "  A cast \"Demystify\" as $remove targeting $death_aura;\n  A cast \"Bilbo's Deadly Slice\"",
        );
    run(
        &source,
        true,
        "$buffed.power = 4;\n$buffed.toughness = 2;\n$death_aura.zone = A.graveyard;\n$victim.zone = B.graveyard;\n$drawn.zone = B.library;",
    );
    let source = ANIMATION
        .replace("colorless: 3, blue: 1", "colorless: 3, blue: 1, white: 1")
        .replace(
            "  A cast $aura targeting $artifact;",
            "  A cast $aura targeting $artifact;\n  A cast \"Demystify\" as $remove targeting $aura;",
        );
    run(
        &source,
        true,
        "$aura.zone = A.graveyard;\n$artifact.card_types = [\"Artifact\"];\n$artifact.subtypes = [\"Equipment\"];\n$drawn.zone = A.hand;",
    );
}
