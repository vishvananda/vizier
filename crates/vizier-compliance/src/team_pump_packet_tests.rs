// Recipient impact review: these eight cases compose the existing team-modifier,
// affinity, convoke, buyback, storm, cascade, Saga and amass typed owners.
// No representation, visibility, action or continuation changes are introduced.
// Shared implementation: vizier-content-magic-compiler's numeric/keyword/Saga lowering,
// vizier-rules typed modifier actions, and vizier-magic's evaluator, cost and
// chapter owners. Positive proof: set.PTK.virtuous-charge,
// set.POR.warrior-s-charge, set.ONE.plated-onslaught, set.FDN.claws-out,
// set.LTR.book-of-mazarbul, set.FUT.haze-of-rage, set.ARB.violent-outburst,
// set.RAV.overwhelm. Negative/expiration foundation IDs include
// foundation.affinity.excludes_other, foundation.affinity.citizens_excludes_other,
// foundation.mana.convoke_color_mismatch, foundation.buyback.mana_unpaid,
// foundation.casting.cascade_declines_cast, foundation.overload.expires and
// foundation.bestow.granted_menace_rejects_single_blocker; the focused tests
// below exercise those rules with these exact Oracle cards. PlayerView admission at
// initial, payment, choice, zone-change and resolution boundaries remains
// unverified on this lane; native checkpoint/replay is not recipient proof.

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
const CASES: &[(&str, &str)] = &[
    (
        "Virtuous Charge",
        include_str!("testdata/sets-PTK-virtuous-charge-mutation.mtg"),
    ),
    (
        "Warrior's Charge",
        include_str!("testdata/sets-POR-warrior-s-charge-mutation.mtg"),
    ),
    (
        "Plated Onslaught",
        include_str!("testdata/sets-ONE-plated-onslaught-mutation.mtg"),
    ),
    ("Claws Out", source!("FDN/claws-out")),
    ("Book of Mazarbul", source!("LTR/book-of-mazarbul")),
    (
        "Haze of Rage",
        include_str!("testdata/sets-FUT-haze-of-rage-mutation.mtg"),
    ),
    ("Violent Outburst", source!("ARB/violent-outburst")),
    ("Overwhelm", include_str!("testdata/overwhelm-probe.mtg")),
];

fn compiler() -> CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            let mut names = CASES.iter().map(|(name, _)| *name).collect::<Vec<_>>();
            names.extend([
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
                "Squire",
                "Chaplain's Blessing",
                "Sliver Construct",
                "Phyrexian Hulk",
                "Aegis Turtle",
            ]);
            CasePackCompiler::for_named_cards(&names).unwrap()
        })
        .clone()
}

fn run(source: &str, category: CaseCategory) -> String {
    let parsed = parse_input(source, "team-pump-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed =
        execute_fixture(fixture, &input).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    assert_eq!(
        executed.report.category, category,
        "{:?}\n{source}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    if category == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(
            executed.report.outcomes[..input.actions.len() - 1]
                .iter()
                .all(|outcome| {
                    matches!(
                        outcome.result(),
                        proto::ActionResult::Committed | proto::ActionResult::Suspended
                    )
                })
        );
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn facts(source: &str, expected: &[&str]) {
    let output = run(source, CaseCategory::Legal);
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}",
        source.split_once("actions {").unwrap().0
    )
}

fn append(source: &str, tail: &str) -> String {
    format!(
        "{}\n{tail}\n}}",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

pub(crate) fn every_team_modifier_expires_without_removing_amass_counters() {
    for (name, source) in CASES {
        let island = if source.starts_with("compliance = 5;") {
            r#"card oracle "b2c6aa39-2d2a-459c-a555-fb48ba993373""#
        } else {
            r#"card "Island""#
        };
        let source = source.replace(
            "state {",
            &format!(
                "state {{\n  turn {{ number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }}\n  {island} as $draw {{ owner = B; zone = B.library; }}"
            ),
        );
        let expired = append(&source, "B attack [$enemy] at A;");
        let output = run(&expired, CaseCategory::Legal);
        for fact in ["$ally.power = 1;", "turn.active_player = B;"] {
            assert!(
                output.lines().any(|line| line == fact),
                "{name}: missing {fact}\n{output}"
            );
        }
        let toughness = if [
            "Virtuous Charge",
            "Warrior's Charge",
            "Haze of Rage",
            "Violent Outburst",
        ]
        .contains(name)
        {
            2
        } else {
            1
        };
        assert!(
            output.contains(&format!("$ally.toughness = {toughness};")),
            "{name}: {output}"
        );
        if *name == "Book of Mazarbul" {
            assert!(output.contains("$created_token_1.power = 3;"));
            assert!(output.contains("$created_token_1.toughness = 3;"));
            assert!(output.contains("$created_token_1.counter[\"+1/+1\"] = 3;"));
        }
    }
}

pub(crate) fn affinity_counts_only_controlled_matching_permanents_and_preserves_white() {
    for index in [2, 3] {
        let source = CASES[index].1;
        let alias = if index == 2 { "onslaught" } else { "claws" };
        let cast = format!("A cast ${alias};");
        // Exact discounted mana passes; neither an enemy match nor an allied
        // creature of the wrong type supplies the missing generic mana.
        run(&actions(source, &cast), CaseCategory::Legal);
        let short = if index == 2 {
            source.replace("colorless: 1", "colorless: 0")
        } else {
            source.replace("colorless: 2", "colorless: 1")
        };
        run(&actions(&short, &cast), CaseCategory::Illegal);
        run(
            &actions(&source.replace("white: 2", "white: 1"), &cast),
            CaseCategory::Illegal,
        );
    }
}

pub(crate) fn convoke_taps_five_helpers_including_one_for_green_and_cannot_reuse_them() {
    let source = CASES[7].1;
    let output = run(&actions(source, "A cast $overwhelm;"), CaseCategory::Legal);
    for helper in ["one", "two", "three", "four", "five"] {
        let fact = format!("$helper_{helper}.tapped = true;");
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
    let colorless = source.replace(
        "card \"Willow Elf\" as $helper_one",
        "card \"Dwarven Trader\" as $helper_one",
    );
    run(
        &actions(&colorless, "A cast $overwhelm;"),
        CaseCategory::Illegal,
    );
    let tapped = source.replace("card \"Dwarven Trader\" as $helper_two { owner = A; controller = A; zone = battlefield; }", "card \"Dwarven Trader\" as $helper_two { owner = A; controller = A; zone = battlefield; tapped = true; }");
    run(
        &actions(&tapped, "A cast $overwhelm;"),
        CaseCategory::Illegal,
    );
    let repeated = source.replace(
        "state {",
        "state {\n card \"Overwhelm\" as $second { owner = A; zone = A.hand; }",
    );
    run(
        &actions(&repeated, "A cast $overwhelm; A cast $second;"),
        CaseCategory::Illegal,
    );
}

pub(crate) fn buyback_is_optional_costed_and_storm_stacks_without_copying_cards_into_hand() {
    let source = CASES[5].1;
    facts(
        &actions(source, "A cast $haze choosing { choice 0 = true; };"),
        &["$haze.zone = A.hand;", "$ally.power = 2;"],
    );
    facts(
        &actions(source, "A cast $haze;"),
        &["$haze.zone = A.graveyard;", "$ally.power = 2;"],
    );
    facts(
        source,
        &[
            "$haze.zone = A.graveyard;",
            "$ally.power = 4;",
            "$enemy.power = 1;",
            "stack.objects = [];",
        ],
    );
    let insufficient = source.replace("red: 2, colorless: 4", "red: 1, colorless: 2");
    run(
        &actions(&insufficient, "A cast $haze choosing { choice 0 = true; };"),
        CaseCategory::Illegal,
    );
}

pub(crate) fn cascade_can_be_declined_without_casting_its_hit() {
    let source = CASES[6].1.replace("choice 0 = $cheap", "choice 0 = []");
    // The chosen hit does not resolve, so only the trigger and original remain.
    let source = source.trim_end().strip_suffix('}').unwrap();
    let source = source
        .rsplit_once("  A pass priority;\n  B pass priority;")
        .unwrap()
        .0;
    facts(
        &format!("{source}}}"),
        &[
            "$outburst.zone = A.graveyard;",
            "$cheap.zone = A.library;",
            "$equal.zone = A.library;",
            "$expensive.zone = A.library;",
            "$land.zone = A.library;",
            "A.life = 20;",
            "$ally.power = 2;",
            "stack.objects = [];",
        ],
    );
}

fn combat_book() -> String {
    let ally = r#"card "Dwarven Trader" as $ally { owner = A; controller = A; zone = battlefield;"#;
    assert!(CASES[4].1.contains(ally), "printed Book combat ally");
    CASES[4].1
        .replace(
            "state {",
            "state {\n card \"Aegis Turtle\" as $one { owner = B; controller = B; zone = battlefield; counters = {\"+0/+1\": 5}; }\n card \"Aegis Turtle\" as $two { owner = B; controller = B; zone = battlefield; counters = {\"+0/+1\": 5}; }",
        )
        .replace(ally, &format!("{ally} controlled_since = before_current_turn;"))
}

fn book_with_army(source: &str, subtypes: &str) -> String {
    let (header, state) = source
        .split_once("\nstate {")
        .expect("printed Book fixture state");
    format!(
        "{header}\ndefinitions {{\n card @army {{ name = \"Army Subtype Witness\"; types = [creature]; subtypes = [{subtypes}]; power = 1; toughness = 1; }}\n}}\n\nstate {{\n card @army as $army {{ owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }}{state}"
    )
}

pub(crate) fn saga_grants_menace_to_the_whole_team_and_expires_it() {
    let source = combat_book();
    run(
        &append(
            &source,
            "A attack [$ally] at B hold; B block [$one -> $ally];",
        ),
        CaseCategory::Illegal,
    );
    facts(
        &append(
            &source,
            "A attack [$ally] at B hold; B block [$one -> $ally, $two -> $ally];",
        ),
        &["$ally.power = 2;", "$ally.toughness = 1;", "B.life = 20;"],
    );
    let army = book_with_army(&source, "orc, army");
    run(
        &append(
            &army,
            "A attack [$army] at B hold; B block [$one -> $army];",
        ),
        CaseCategory::Illegal,
    );
    // The same granted attacker can be blocked by one creature on the next
    // turn, after both temporary power and menace have expired.
    let expired = source.replace("state {", "state {\n turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }\n card \"Island\" as $draw_b { owner = B; zone = B.library; }\n card \"Island\" as $draw_a { owner = A; zone = A.library; }");
    facts(
        &append(
            &expired,
            "B attack [$enemy] at A; A attack [$ally] at B hold; B block [$one -> $ally];",
        ),
        &[
            "$ally.power = 1;",
            "$ally.toughness = 1;",
            "$one.damage = 1;",
        ],
    );
}

pub(crate) fn saga_amasses_an_existing_army_and_adds_lore_after_its_controllers_draw() {
    let source = book_with_army(CASES[4].1, "army");
    facts(
        &source,
        &[
            "$army.power = 5;",
            "$army.toughness = 4;",
            "$army.subtypes = [\"Army\", \"Orc\"];",
            "$army.counter[\"+1/+1\"] = 3;",
        ],
    );
    let natural = CASES[4].1.replace("state {", "state {\n turn { number = 2; active = A; phase = beginning; step = draw; }\n priority { holder = A; started_with = A; passed = []; }")
        .replace("card \"Book of Mazarbul\" as $book { owner = A; zone = hand; }", "card \"Book of Mazarbul\" as $book { owner = A; controller = A; zone = battlefield; counters = {\"lore\": 1}; }");
    facts(
        &actions(
            &natural,
            "A pass priority; B pass priority; A pass priority; B pass priority;",
        ),
        &[
            "$book.zone = battlefield;",
            "$book.counter[\"lore\"] = 2;",
            "$created_token_1.power = 2;",
            "$created_token_1.counter[\"+1/+1\"] = 2;",
        ],
    );
}

pub(crate) fn team_modifiers_do_not_extend_to_later_entries_or_new_incarnations() {
    for (name, source) in CASES {
        // The public Claws Out fixture stays strict Oracle-ID. Only this
        // private mutation combines its team pump with hypothetical free spells.
        let source = if *name == "Claws Out" {
            include_str!("testdata/claws-out-team-pump-original.mtg")
        } else {
            source
        };
        let source = if ["Haze of Rage", "Violent Outburst"].contains(name) {
            source.to_string()
        } else {
            let (prefix, suffix) = source
                .rsplit_once("  A pass priority;\n  B pass priority;")
                .unwrap();
            format!("{prefix}{suffix}")
        };
        let definitions = "card @late { name = \"Generic Late Creature\"; types = [creature]; power = 1; toughness = 1; abilities { keyword flash; } }\n card @destroy { name = \"Generic Departure Spell\"; types = [instant]; oracle_text = \"Destroy target creature.\"; }\n card @return { name = \"Generic Reentry Spell\"; types = [instant]; oracle_text = \"Return target creature card from your graveyard to the battlefield.\"; }";
        let source = if source.contains("definitions {") {
            source.replacen(
                "definitions {",
                &format!("definitions {{\n {definitions}"),
                1,
            )
        } else {
            source.replacen(
                "state {",
                &format!("definitions {{\n {definitions}\n}}\nstate {{"),
                1,
            )
        };
        let source = source
            .replace("state {", "state {\n turn { number = 2; active = A; phase = postcombat_main; step = none; upcoming = [B, A]; }\n card @late as $late { owner = A; zone = A.hand; }");
        facts(
            &append(&source, "A cast $late;"),
            &[
                "$late.zone = battlefield;",
                "$late.power = 1;",
                "$late.toughness = 1;",
            ],
        );
        let returned = append(
            &source,
            "A cast @destroy as $destroy targeting $ally; A cast @return as $return targeting $ally;",
        );
        let toughness = if [
            "Virtuous Charge",
            "Warrior's Charge",
            "Haze of Rage",
            "Violent Outburst",
        ]
        .contains(name)
        {
            2
        } else {
            1
        };
        facts(
            &returned,
            &[
                "$ally.zone = battlefield;",
                "$ally.power = 1;",
                &format!("$ally.toughness = {toughness};"),
            ],
        );
    }
}
