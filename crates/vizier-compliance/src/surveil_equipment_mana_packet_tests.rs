//! Counterexamples complement the canonical land, Equipment and mana cases.
//! These compose existing native shapes; recipient admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const LANDS: [&str; 6] = [
    include_str!("../../../compliance/cases/sets/MKM/thundering-falls.mtg"),
    include_str!("../../../compliance/cases/sets/MKM/undercity-sewers.mtg"),
    include_str!("../../../compliance/cases/sets/MKM/meticulous-archive.mtg"),
    include_str!("../../../compliance/cases/sets/MKM/shadowy-backstreet.mtg"),
    include_str!("../../../compliance/cases/sets/MKM/underground-mortuary.mtg"),
    include_str!("../../../compliance/cases/sets/MKM/raucous-theater.mtg"),
];
const FANATIC: &str = include_str!("testdata/fanatic-of-rhonas-legacy.mtg");
const EQUIPMENT: &str = include_str!("../../../compliance/cases/sets/NPH/batterskull.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Thundering Falls",
            "Undercity Sewers",
            "Meticulous Archive",
            "Shadowy Backstreet",
            "Underground Mortuary",
            "Raucous Theater",
            "Gerrard's Battle Cry",
            "Phyrexian Reclamation",
            "Seal of Strength",
            "Seal of Fire",
            "Fanatic of Rhonas",
            "Batterskull",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, expected: CaseCategory) -> String {
    let compiler = compiler();
    let parsed = parse_input(source, "surveil-equipment-mana-packet.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.category, expected,
        "{:?}\n{source}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        executed.report
    );
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

#[test]
fn each_surveil_land_can_keep_the_card_and_cannot_use_tapped_entry_or_bury_the_second_card() {
    for source in LANDS {
        let keep = source.replace("choice 0 = ordered [$top]", "choice 0 = ordered []");
        facts(
            &run(&keep, CaseCategory::Legal),
            &[
                "$entered.tapped = true;",
                "$top.zone = A.library;",
                "$bottom.zone = A.library;",
            ],
        );
        run(
            &actions(
                source,
                "A play $entered; A activate $entered ability printed 3;",
            ),
            CaseCategory::Illegal,
        );
        let bad_choice = actions(
            source,
            "A play $entered; A pass priority; B pass priority; A choose for $entered choice 0 = ordered [$bottom];",
        );
        let parsed = parse_input(&bad_choice, "uninspected-surveil-card.mtg").unwrap();
        let pack = compiler().compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let refused = execute_fixture(build_fixture(&input, pack).unwrap(), &input)
            .expect("an uninspected card is an illegal answer");
        assert_eq!(refused.report.category, CaseCategory::Illegal);
        assert_eq!(
            refused.report.diagnostic.as_deref(),
            Some("object-group answer is outside the pending choice")
        );
    }
}

pub(crate) fn fanatic_mana_threshold_checks_controller_power_tapping_and_summoning_sickness() {
    let mana = actions(FANATIC, "A activate $ferocious_source ability printed 2;");
    for invalid in [
        mana.replace("power = 4;", "power = 3;"),
        mana.replace(
            "card @strong_creature as $strong { owner = A; controller = A;",
            "card @strong_creature as $strong { owner = B; controller = B;",
        ),
        mana.replace(
            "controlled_since = before_current_turn;",
            "controlled_since = 2;",
        ),
        mana.replace("tapped = false;", "tapped = true;"),
        actions(
            FANATIC,
            "A activate $ferocious_source ability printed 2; A activate $ferocious_source ability printed 2;",
        ),
    ] {
        run(&invalid, CaseCategory::Illegal);
    }
    let basic = actions(
        &FANATIC.replace("power = 4;", "power = 3;"),
        "A activate $basic_source ability printed 1; A cast @green_spell as $green_spell;",
    );
    facts(
        &run(&basic, CaseCategory::Legal),
        &[
            "$basic_source.tapped = true;",
            "$green_spell.zone = battlefield;",
        ],
    );
}

pub(crate) fn fanatic_eternalize_requires_graveyard_sorcery_timing_and_full_payment() {
    let paid = FANATIC
        .replace(
            "mana A = { colorless: 1 };",
            "mana A = { colorless: 2, green: 2 };",
        )
        .replace("tapped = false;", "tapped = true;");
    let activation = actions(&paid, "A activate $eternalizer ability printed 3;");
    facts(
        &run(&activation, CaseCategory::Legal),
        &[
            "$eternalizer.zone = exile;",
            "$created_token_1.power = 4;",
            "$created_token_1.colors = [black];",
        ],
    );
    let boundary = actions(&paid, "A activate $eternalizer ability printed 3 hold;");
    let output = run(&boundary, CaseCategory::Legal);
    facts(&output, &["$eternalizer.zone = exile;"]);
    assert!(!output.contains("$created_token_1.zone"), "{output}");
    for invalid in [
        activation.replace("zone = A.graveyard;", "zone = A.hand;"),
        activation.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        ),
        activation.replace("colorless: 2, green: 2", "colorless: 1, green: 2"),
        activation.replace("colorless: 2, green: 2", "colorless: 3, green: 1"),
        actions(
            &paid,
            "A activate $eternalizer ability printed 3; A activate $eternalizer ability printed 3;",
        ),
    ] {
        run(&invalid, CaseCategory::Illegal);
    }
}

pub(crate) fn batterskull_return_uses_owner_and_living_weapon_survives_source_departure() {
    let foreign = EQUIPMENT.replace(
        "as $equipper { owner = A; controller = A;",
        "as $equipper { owner = B; controller = A;",
    );
    facts(
        &run(
            &actions(&foreign, "A activate $equipper ability printed 3;"),
            CaseCategory::Legal,
        ),
        &["$equipper.zone = B.hand;"],
    );
    let pending = actions(
        EQUIPMENT,
        "A cast $living_weapon; A activate $living_weapon ability printed 3; A pass priority; B pass priority;",
    );
    let output = run(&pending, CaseCategory::Legal);
    facts(
        &output,
        &["$living_weapon.zone = A.hand;", "stack.objects = [];"],
    );
    assert!(
        !output.contains("$created_token_1.zone = battlefield;"),
        "{output}"
    );
    // The case pays from 18 Wastes. Keep only the first `count` of them.
    let keep_lands = |count: usize| {
        let mut source = EQUIPMENT.to_owned();
        for index in count + 1..=18 {
            let line = format!(
                "card \"Wastes\" as $a_wastes_{index} {{ owner = A; controller = A; zone = battlefield; }}"
            );
            assert!(source.contains(&line));
            source = source.replace(&line, "");
        }
        source
    };
    let short_equip = actions(
        &keep_lands(4),
        "A activate $equipper ability printed 4 targeting $carrier;",
    );
    run(&short_equip, CaseCategory::Illegal);
    let short_return = actions(&keep_lands(2), "A activate $equipper ability printed 3;");
    run(&short_return, CaseCategory::Illegal);
    let late_equip = actions(
        &EQUIPMENT.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        ),
        "A activate $equipper ability printed 4 targeting $carrier;",
    );
    run(&late_equip, CaseCategory::Illegal);
    // B can pay the cost, so only control of the source refuses it.
    let lands = crate::script_permanents::named("B", "Wastes", "b_wastes", 1..=5);
    let foreign_activation = EQUIPMENT.replacen("state {", &format!("state {{{lands}"), 1);
    run(
        &actions(
            &foreign_activation,
            "A pass priority; B activate $equipper ability printed 3;",
        ),
        CaseCategory::Illegal,
    );
    let their_creature = EQUIPMENT.replace(
        "owner = A; controller = A; zone = battlefield;\n    controlled_since",
        "owner = B; controller = B; zone = battlefield;\n    controlled_since",
    );
    run(
        &actions(
            &their_creature,
            "A activate $equipper ability printed 4 targeting $carrier;",
        ),
        CaseCategory::Illegal,
    );
}
