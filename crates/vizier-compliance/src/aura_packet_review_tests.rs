//! Recipient impact: enchant unions and legendary predicates, an attached-type
//! condition, spell-only mana and an exact created-object delayed capture.
//! Owners: `magic_selection`, `permanent_condition`, mana, `creation_batch`, schedule.
//! Positive proof: `foundation.auras.attached_colorless_land_replacement`,
//! `foundation.auras.legendary_ward_spell_only_mana`,
//! `foundation.auras.attached_type_conditional_benefits`,
//! `foundation.auras.power_token_batch_delayed_exile`.
//! Counterexamples below cover target rejection, payments, source departure,
//! independent delayed batches and `foundation.auras.power_token_batch_excludes_unrelated`.
//! Native replay is checked. Recipient admission, both serialized views and
//! independent recipient roots remain unverified on this lane's integration base.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const MOON_MUTATION: &str =
    include_str!("testdata/attached-colorless-land-replacement-private-mutations.mtg");
const LEYLINE: &str = include_str!("testdata/legendary-ward-spell-only-mana-review.mtg");
const EMBRACE_MUTATION: &str =
    include_str!("testdata/attached-type-conditional-benefits-private-mutations.mtg");
const MASTERY: &str = include_str!(
    "../../../compliance/cases/foundation/05-effects/power-token-batch-delayed-exile.mtg"
);
const MASTERY_MUTATION: &str = include_str!("testdata/elemental-mastery-activation-review.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}
fn run(source: &str, legal: bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Lightning Bolt",
            "Murder",
            "Qilin's Blessing",
            "Giant Octopus",
            "Kalonian Tusker",
            "Llanowar Elves",
            "Spatial Contortion",
            "Wastes",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "aura-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
        .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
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
    let earlier = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..earlier]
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
        assert!(
            !matches!(
                result.report.diagnostic.as_deref(),
                Some("no_priority" | "priority_unavailable" | "decision_pending")
            ),
            "{:?}",
            result.report
        );
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}
fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn moon_replaces_each_allowed_type_and_removes_the_original_mana_ability() {
    for (before, after) in [
        ("types = [creature];", "types = [land];"),
        ("types = [creature];", "types = [creature, artifact];"),
    ] {
        let source = MOON_MUTATION.replace(before, after);
        facts(
            &run(&source, true),
            &[
                "$target.card_types = [\"Land\"];",
                "$target.colors = [];",
                "$payoff.zone = battlefield;",
            ],
        );
    }
    run(
        &actions(
            MOON_MUTATION,
            "A cast $aura targeting $target; A activate $target ability printed 1 producing green;",
        ),
        false,
    );
    let invalid = MOON_MUTATION.replace("types = [creature];", "types = [artifact];");
    run(&actions(&invalid, "A cast $aura targeting $target;"), false);
}

pub(crate) fn leyline_requires_a_legendary_creature_and_cannot_pay_activation_costs() {
    for invalid in [
        LEYLINE.replace("supertypes = [legendary];", ""),
        LEYLINE.replace("types = [creature];", "types = [land];"),
    ] {
        run(&actions(&invalid, "A cast $aura targeting $target;"), false);
    }
    let source = LEYLINE.replace(
        "    toughness = 5;",
        "    toughness = 5; oracle_text = \"{1}: You gain 1 life.\";",
    );
    run(
        &actions(
            &source,
            "A cast $aura targeting $target; A activate $target ability printed 3 choosing { mode_group 1 = [mode 1]; }; A activate $target ability printed 1;",
        ),
        false,
    );
}

pub(crate) fn leyline_mixed_mana_pays_five_colors_and_ward_counters_without_payment() {
    let mixed = LEYLINE.replace("mana_cost = [generic 5]", "mana_cost = [colored white 1, colored blue 1, colored black 1, colored red 1, colored green 1]");
    facts(
        &run(
            &actions(
                &mixed,
                "A cast $aura targeting $target; A activate $target ability printed 2 choosing { mode_group 1 = [mode 50]; }; A cast @payoff as $payoff;",
            ),
            true,
        ),
        &["$payoff.zone = A.graveyard;"],
    );
    let unpaid = LEYLINE.replace("red: 1, colorless: 2", "red: 1");
    facts(
        &run(
            &actions(
                &unpaid,
                "A cast $aura targeting $target; A pass priority; B cast \"Lightning Bolt\" as $bolt targeting $target; B payment cancel;",
            ),
            true,
        ),
        &["$target.damage = 0;", "$bolt.zone = B.graveyard;"],
    );
}

pub(crate) fn embrace_grants_both_benefits_to_a_land_creature_and_loses_the_grant_on_departure() {
    let source = EMBRACE_MUTATION.replace(
        "types = [land];",
        "types = [land, creature]; power = 1; toughness = 1;",
    );
    facts(
        &run(&source, true),
        &[
            "$land.power = 3;",
            "$land.toughness = 3;",
            "$payoff.zone = battlefield;",
        ],
    );
    run(
        &actions(
            EMBRACE_MUTATION,
            "A cast $creature_aura targeting $creature; A activate $creature ability printed 1 producing green;",
        ),
        false,
    );
    let source = EMBRACE_MUTATION.replace("definitions {", "definitions { card @remove { name = \"Generic Aura Removal\"; types = [instant]; oracle_text = \"Destroy target enchantment.\"; }");
    run(
        &actions(
            &source,
            "A cast $land_aura targeting $land; A cast @remove as $remove targeting $land_aura; A activate $land ability printed 1 producing green;",
        ),
        false,
    );
}

pub(crate) fn mastery_uses_resolution_power_and_retains_tokens_after_source_departure() {
    let source = MASTERY.replace("red: 4", "red: 4, white: 1");
    let body = r#"A cast $aura targeting $target; A activate $target ability printed 1 hold; A cast "Qilin's Blessing" as $pump targeting $target; A pass priority; B pass priority;"#;
    facts(
        &run(&actions(&source, body), true),
        &[
            "$created_token_5.zone = battlefield;",
            "$created_token_1.power = 1;",
            "$created_token_1.toughness = 1;",
            "$created_token_1.colors = [red];",
            "$created_token_1.subtypes = [\"Elemental\"];",
        ],
    );
    let source = MASTERY.replace("red: 4", "red: 4, black: 2, colorless: 1");
    let body = r#"A cast $aura targeting $target; A activate $target ability printed 1 hold; A cast "Murder" as $remove targeting $target; A pass priority; B pass priority;"#;
    facts(
        &run(&actions(&source, body), true),
        &[
            "$created_token_3.zone = battlefield;",
            "$target.zone = A.graveyard;",
        ],
    );
}

pub(crate) fn mastery_delayed_exile_ignores_other_tokens_created_by_the_same_source() {
    let source = MASTERY_MUTATION.replace(
        "power = 3; toughness = 3;",
        "power = 3; toughness = 3; oracle_text = \"{0}: Create a 1/1 green Elf creature token.\";",
    );
    let body = "A activate $target ability printed 1; A cast $aura targeting $target; A activate $target ability printed 2; A attack [$created_token_2, $created_token_3, $created_token_4] at B; A pass priority; B pass priority; A pass priority; B pass priority;";
    facts(
        &run(&actions(&source, body), true),
        &[
            "B.life = 17;",
            "$created_token_1.zone = battlefield;",
            "$created_token_1.subtypes = [\"Elf\"];",
        ],
    );
}

pub(crate) fn mastery_zero_and_negative_power_create_no_tokens() {
    for power in [0, -2] {
        let source = MASTERY_MUTATION.replace("power = 3;", &format!("power = {power};"));
        facts(
            &run(
                &actions(
                    &source,
                    "A cast $aura targeting $target; A activate $target ability printed 1;",
                ),
                true,
            ),
            &["battlefield.objects = [$aura, $target];"],
        );
    }
}

pub(crate) fn mastery_repeated_activations_keep_separate_end_step_batches() {
    let source = MASTERY_MUTATION.replace("phase = precombat_main", "phase = postcombat_main")
        .replace("definitions {", "definitions { card @untap { name = \"Generic Repeated Activation Untap\"; types = [instant]; oracle_text = \"Untap target creature.\"; }");
    let body = "A cast $aura targeting $target; A activate $target ability printed 1; A pass priority; B pass priority; A cast @untap as $untap targeting $target; A activate $target ability printed 1; A pass priority; B pass priority;";
    facts(
        &run(&actions(&source, body), true),
        &[
            "$created_token_1.zone = battlefield;",
            "$created_token_2.zone = battlefield;",
            "$created_token_3.zone = battlefield;",
            "turn.number = 3;",
        ],
    );
}

pub(crate) fn embrace_tracks_type_changes_and_restores_its_creature_bonus() {
    let source = EMBRACE_MUTATION.replace("definitions {", r#"definitions {
        card @change { name = "Generic Attached Land Transformation"; mana_cost = [generic 2, colored green 1]; types = [enchantment]; subtypes = [aura]; oracle_text = "Enchant creature, land, or planeswalker\nEnchanted permanent is a colorless land with \"{T}: Add {C}\" and loses all other card types and abilities."; }
        card @remove { name = "Generic Remove Transformation"; types = [instant]; oracle_text = "Destroy target enchantment."; }
    "#).replace("mana_cost = [generic 2]; types = [artifact]", "mana_cost = [colored green 2]; types = [artifact]");
    let transformed =
        "A cast $creature_aura targeting $creature; A cast @change as $change targeting $creature;";
    facts(
        &run(&actions(&source, transformed), true),
        &["$creature.card_types = [\"Land\"];"],
    );
    // The newer transformation removes the older Aura's granted mana ability.
    run(
        &actions(
            &source,
            &format!("{transformed} A cast @payoff as $payoff;"),
        ),
        false,
    );
    let restored = format!("{transformed} A cast @remove as $remove targeting $change;");
    facts(
        &run(&actions(&source, &restored), true),
        &[
            "$creature.power = 3;",
            "$creature.toughness = 3;",
            "$creature.card_types = [\"Creature\"];",
            "$change.zone = A.graveyard;",
        ],
    );
}
