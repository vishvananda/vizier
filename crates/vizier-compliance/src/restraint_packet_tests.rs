//! Existing attachment, granted-ability, Blight and entry-modal compositions.
//! Owners: `compiler_activated`, `compiler_triggers`, attachment continuous
//! contributions, attached-object incarnation capture and mana payment.
//! Positive proof: the eight assigned set cases and
//! `foundation.effects.attached_sacrifice_life_controller` /
//! `foundation.effects.entry_modal_defined_and_treasure_tokens`.
//! Negative proof: each assigned Aura's enchant/attack/block refusals below,
//! unpaid activations, foreign Blight payment and an expired granted ability.
//! No representation changes. Native evidence only; recipient admission remains
//! unverified without a source-bound report from the unified integration checkout.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const AURAS: &[&str] = &[
    "Spiral into Solitude",
    "Compulsory Rest",
    "Utopia Vow",
    "Cooped Up",
    "Dreadful Apathy",
    "Cage of Hands",
    "Choking Restraints",
];
const ATTACK: &str =
    include_str!("testdata/attached-combat-prohibition-rejects-attack-original.mtg");
const BLOCK: &str = include_str!("testdata/attached-combat-prohibition-rejects-block-original.mtg");
const REST: &str = include_str!("testdata/compulsory-rest-probe.mtg");
const VOW: &str = include_str!("testdata/utopia-vow-probe.mtg");
const SPIRAL: &str = include_str!("testdata/spiral-into-solitude-probe.mtg");
const EXILE: &str =
    include_str!("testdata/attached-exile-ignores-departed-incarnation-original.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{\n{body}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, rejected: bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        let mut names = AURAS.to_vec();
        names.extend([
            "Exhibition Magician",
            "Grizzly Bears",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ]);
        CasePackCompiler::for_named_cards(&names).unwrap()
    });
    let parsed = parse_input(source, "restraint-packet-counterexample.mtg").unwrap();
    let names = AURAS
        .iter()
        .copied()
        .chain([
            "Exhibition Magician",
            "Grizzly Bears",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &names)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    let report = &executed.report;
    assert_eq!(
        report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{report:?}\n{source}"
    );
    assert_eq!(
        report.outcomes.len(),
        input.actions.len(),
        "{report:?}\n{source}"
    );
    let preceding = input.actions.len() - usize::from(rejected);
    assert!(
        report.outcomes[..preceding].iter().all(|outcome| matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )),
        "{report:?}\n{source}"
    );
    if rejected {
        assert_eq!(
            report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            !matches!(
                report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable" | "sorcery_timing")
            ),
            "{report:?}\n{source}"
        );
    } else {
        assert!(report.replay_checked);
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

pub(crate) fn each_aura_rejects_attack_block_and_noncreature_enchantment() {
    for name in AURAS {
        for template in [ATTACK, BLOCK] {
            let source = template
                .replace("A cast @restraint", &format!("A cast \"{name}\""))
                .replace("white: 2", "white: 6, green: 2");
            run(&source, true);
        }
        let source = actions(
            ATTACK,
            &format!("A cast \"{name}\" as $aura targeting $land;"),
        )
        .replace("white: 2", "white: 6, green: 2");
        run(&source, true);
    }
}

pub(crate) fn granted_abilities_use_creature_controller_and_end_with_aura() {
    run(REST, false);
    run(&REST.replace("colorless: 2", "colorless: 1"), true);
    run(
        &actions(
            REST,
            "A cast \"Compulsory Rest\" as $aura targeting $creature; A activate $creature ability printed 1;",
        ),
        true,
    );
    let removed = VOW.replace("green: 2", "green: 4");
    run(
        &actions(
            &removed,
            "A cast \"Utopia Vow\" as $aura targeting $creature; A cast \"Naturalize\" as $remove targeting $aura; A activate $creature ability printed 1 producing red;",
        ),
        true,
    );
    let fresh = VOW
        .replace(
            "zone = battlefield; controlled_since = before_current_turn;",
            "zone = hand;",
        )
        .replace("green: 2", "green: 2, red: 1");
    run(
        &actions(
            &fresh,
            "A cast $creature; A cast \"Utopia Vow\" as $aura targeting $creature; A activate $creature ability printed 1 producing red;",
        ),
        true,
    );
    run(
        &actions(
            VOW,
            "A cast \"Utopia Vow\" as $aura targeting $creature; A activate $creature ability printed 1 producing colorless;",
        ),
        true,
    );
    let source = VOW.replace(
        "state {",
        "state {\n  card \"Island\" as $draw { owner = A; zone = library; }",
    );
    for (color, cast) in [
        (
            "white",
            "A cast \"Healing Salve\" as $spell choosing { mode_group 1 = [mode 1]; target_group 1 = [A]; };",
        ),
        ("blue", "A cast \"Reach Through Mists\" as $spell;"),
        ("black", "A cast \"Dark Ritual\" as $spell;"),
        ("red", "A cast \"Lightning Bolt\" as $spell targeting B;"),
        (
            "green",
            "A cast \"Giant Growth\" as $spell targeting $creature;",
        ),
    ] {
        let proof = actions(
            &source,
            &format!(
                "A cast \"Utopia Vow\" as $aura targeting $creature; A activate $creature ability printed 1 producing {color}; {cast}"
            ),
        );
        let result = run(&proof, false);
        assert!(result.contains("$creature.tapped = true;"));
        assert!(result.contains("$spell.zone = A.graveyard;"));
    }
}

pub(crate) fn activation_costs_are_required_and_blight_cannot_use_opponent_creature() {
    for (name, mana) in [
        ("Cooped Up", 2),
        ("Dreadful Apathy", 3),
        ("Cage of Hands", 3),
        ("Choking Restraints", 3),
    ] {
        let source = actions(
            ATTACK,
            &format!(
                "A cast \"{name}\" as $aura targeting $victim; A activate $aura ability printed 3;"
            ),
        )
        .replace("white: 2", &format!("white: {mana}"));
        run(&source, true);
    }
    run(&SPIRAL.replace("white: 4", "white: 2"), true);
    run(
        &SPIRAL.replace("sacrifice = $blight", "sacrifice = $enchanted"),
        true,
    );
    let result = run(SPIRAL, false);
    assert!(result.contains("$blight.counter[\"-1/-1\"] = 1;"));
    assert!(result.contains("$blight.zone = battlefield;"));
}

pub(crate) fn attached_exile_keeps_original_incarnation_and_survives_source_sacrifice() {
    for name in [
        "Cooped Up",
        "Dreadful Apathy",
        "Choking Restraints",
        "Spiral into Solitude",
    ] {
        let mut source = EXILE
            .replace("card @aura as $aura", &format!("card \"{name}\" as $aura"))
            .replace("white: 2, colorless: 2", "white: 10, colorless: 10")
            .replace("ability printed 4 hold", "ability printed 3 hold");
        if name == "Spiral into Solitude" {
            source = source.replace(
                "ability printed 3 hold;",
                "ability printed 3 hold choosing { sacrifice = $coven_three; };",
            );
        }
        let result = run(&source, false);
        assert!(result.contains("$target.zone = B.hand;"), "{result}");
        assert!(result.contains("$aura.zone = A.graveyard;"), "{result}");
    }
}

pub(crate) fn reusable_grant_and_modal_token_foundations() {
    for source in [
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-sacrifice-life-controller.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/entry-modal-defined-and-treasure-tokens.mtg"
        ),
    ] {
        run(source, false);
    }
}
