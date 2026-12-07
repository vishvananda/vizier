//! Oracle-card counterexamples complement the canonical set fixtures.
//! These compose existing combat, ward, death-damage and incubation owners;
//! recipient admission remains unverified by these native-only tests.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const HAG: &str = include_str!("../../../compliance/cases/sets/EVE/stalker-hag.mtg");
const NIP: &str = include_str!("testdata/sets-EVE-nip-gwyllion-mutation.mtg");
const VAMPIRE: &str = include_str!("testdata/hybrid-vizkopa-vampire.mtg");
const CAVALIERS: &str = include_str!("../../../compliance/cases/sets/SHM/wilt-leaf-cavaliers.mtg");
const SHIELDMATE: &str = include_str!("testdata/hybrid-vernadi-shieldmate.mtg");
const FROGS: &str = include_str!("../../../compliance/cases/sets/TMT/punk-frogs.mtg");
const FIEND: &str = include_str!("testdata/footlight-fiend-probe.mtg");
const EYES: &str = include_str!("../../../compliance/cases/sets/MOM/eyes-of-gitaxias.mtg");

fn actions(source: &str, body: &str) -> String {
    let header = source.split_once("actions {").unwrap().0;
    format!("{header}actions {{ {body} }}")
}

fn run(source: &str, legal: bool) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Stalker Hag",
            "Nip Gwyllion",
            "Vizkopa Vampire",
            "Wilt-Leaf Cavaliers",
            "Vernadi Shieldmate",
            "Punk Frogs",
            "Footlight Fiend",
            "Eyes of Gitaxias",
            "Forest",
            "Swamp",
            "Island",
            "Mountain",
            "Plains",
            "Lightning Bolt",
            "Dwarven Trader",
            "Jace Beleren",
            "Unsummon",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "hybrid-keyword-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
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
    assert_eq!(result.report.outcomes.len(), input.actions.len());
    let successful = input.actions.len() - usize::from(!legal);
    assert!(
        result.report.outcomes[..successful]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if legal {
        assert!(result.report.replay_checked);
    } else {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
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

pub(crate) fn each_landwalk_checks_only_the_defenders_land_types() {
    for land in ["$swamp", "$forest"] {
        // Move just one land out of the battlefield: either keyword alone must forbid blocking.
        let source = HAG.replace(
            &format!("as {land} {{ owner = B; controller = B; zone = battlefield; }}"),
            &format!("as {land} {{ owner = B; zone = B.hand; }}"),
        );
        run(&source, false);
    }
    let source = HAG.replace(
        "owner = B; controller = B; zone = battlefield; }",
        "owner = A; controller = A; zone = battlefield; }",
    );
    facts(
        &run(&source, true),
        &["$hag.zone = A.graveyard;", "B.life = 20;"],
    );
}

pub(crate) fn lifelink_gains_for_the_controller_even_when_the_source_dies() {
    for (source, alias, life, blocker, lethal_blocker) in [
        (
            NIP,
            "$nip",
            "A.life = 21;",
            r#"card "Crimson Kobolds" as $blocker"#,
            r#"card "Dwarven Trader" as $blocker"#,
        ),
        (
            VAMPIRE,
            "$vampire",
            "A.life = 23;",
            "power = 0;",
            "power = 1;",
        ),
    ] {
        let body = format!("A attack [{alias}] at B hold; B block [];");
        facts(&run(&actions(source, &body), true), &[life]);
        assert!(source.contains(blocker));
        let source = source
            .replace("owner = A; controller = A;", "owner = B; controller = A;")
            .replace(blocker, lethal_blocker);
        facts(
            &run(&source, true),
            &[
                life,
                &format!("{alias}.zone = B.graveyard;"),
                "B.life = 20;",
            ],
        );
    }
}

pub(crate) fn vigilance_leaves_attacking_creatures_untapped_but_requires_readiness() {
    for (source, alias) in [(CAVALIERS, "$cavaliers"), (SHIELDMATE, "$shieldmate")] {
        facts(
            &run(
                &actions(source, &format!("A attack [{alias}] at B hold;")),
                true,
            ),
            &[&format!("{alias}.tapped = false;")],
        );
        let tapped = source.replace(
            "controlled_since = before_current_turn;",
            "tapped = true; controlled_since = before_current_turn;",
        );
        run(
            &actions(&tapped, &format!("A attack [{alias}] at B hold;")),
            false,
        );
        let fresh = source
            .replace(
                "zone = battlefield; controlled_since = before_current_turn;",
                "zone = A.hand;",
            )
            .replace("state {", "state { mana A = { white: 3 }; ");
        run(
            &actions(
                &fresh,
                &format!("A cast {alias}; A attack [{alias}] at B hold;"),
            ),
            false,
        );
    }
}

pub(crate) fn incubation_has_a_noncreature_front_and_requires_two_to_transform() {
    let cast = "A cast $eyes hold; A pass priority; B pass priority;";
    facts(
        &run(&actions(EYES, cast), true),
        &[
            "$created_token_1.name = \"Incubator Token\";",
            "$created_token_1.controller = A;",
            "$created_token_1.card_types = [\"Artifact\"];",
            "$created_token_1.subtypes = [\"Incubator\"];",
            "$created_token_1.counter[\"+1/+1\"] = 3;",
            "$draw.zone = A.hand;",
        ],
    );
    run(&EYES.replace("colorless: 4", "colorless: 3"), false);
    facts(
        &run(EYES, true),
        &[
            "$created_token_1.power = 3;",
            "$created_token_1.toughness = 3;",
        ],
    );
    run(
        &actions(
            EYES,
            &format!(
                "{cast} A activate $created_token_1 ability printed 1; A activate $created_token_1 ability printed 1;"
            ),
        ),
        false,
    );
}

pub(crate) fn ward_ignores_own_spells_and_counters_opponents_abilities() {
    let own = FROGS.replace("mana A = { red: 2, colorless: 3 };", "mana B = { red: 1 };");
    facts(
        &run(
            &actions(&own, "B cast \"Lightning Bolt\" as $own targeting $frogs;"),
            true,
        ),
        &["$frogs.damage = 3;", "stack.objects = [];"],
    );
    let ability = FROGS.replace("state {", r#"definitions {
        card @pinger { name = "Generic Targeting Pinger"; types = [creature]; power = 1; toughness = 1;
          abilities { activated deal_damage target 1 { mana_cost = []; taps_source = true; } } }
      }
      state {
        card @pinger as $pinger { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }
    "#);
    facts(
        &run(
            &actions(
                &ability,
                "A activate $pinger ability printed 1 targeting $frogs; A payment cancel; A pass priority; B pass priority;",
            ),
            true,
        ),
        &[
            "$frogs.damage = 0;",
            "$pinger.tapped = true;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn death_damage_targets_players_and_planeswalkers_but_not_lands() {
    let player = FIEND.replace("choice 0 = $victim", "choice 0 = B");
    facts(
        &run(&player, true),
        &["B.life = 19;", "$fiend.zone = A.graveyard;"],
    );
    let victim =
        "card \"Balduvian Bears\" as $victim { owner = B; controller = B; zone = battlefield; }";
    assert!(FIEND.contains(victim), "printed victim anchor");
    let walker = FIEND.replace(victim, "card \"Jace Beleren\" as $victim { counters = {\"loyalty\": 3}; owner = B; controller = B; zone = battlefield; }");
    facts(&run(&walker, true), &["$victim.counter[\"loyalty\"] = 2;"]);
    let land = FIEND
        .replace(
            victim,
            "card \"Plains\" as $victim { owner = B; controller = B; zone = battlefield; }",
        )
        .split_once("A choose")
        .unwrap()
        .0
        .to_owned();
    run(
        &format!("{land}A choose for $fiend choice 0 = $victim; }}"),
        false,
    );
    let bounce = FIEND.replace("black: 2", "black: 2, blue: 1");
    facts(
        &run(
            &actions(&bounce, "A cast \"Unsummon\" as $bounce targeting $fiend;"),
            true,
        ),
        &[
            "$fiend.zone = A.hand;",
            "$victim.damage = 0;",
            "stack.objects = [];",
        ],
    );
}
