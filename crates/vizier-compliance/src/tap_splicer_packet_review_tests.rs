//! Review of existing additional tap costs, modal entry pumps, token creation,
//! and static keyword selectors. Positive set cases: set.UDS.opposition,
//! set.WTH.llanowar-behemoth, set.ALA.topan-ascetic, set.NPH.tormentor-exarch,
//! set.NPH.wing-splicer, set.NPH.sensor-splicer, set.NPH.maul-splicer,
//! set.STH.volrath-s-gardens. Negative targets/payments/timing and source
//! departure are exercised below through the same compiler and runtime owners.
//! No new representation or recipient mapping. Recipient support is unverified
//! on this pre-cutover base; native evidence is not `PlayerView` admission.

use vizier_protocol::vizier::test::compliance::v1::ActionResult;

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const OPPOSITION: &str = include_str!("../../../compliance/cases/sets/UDS/opposition.mtg");
const BEHEMOTH: &str = include_str!("../../../compliance/cases/sets/WTH/llanowar-behemoth.mtg");
const ASCETIC: &str = include_str!("../../../compliance/cases/sets/ALA/topan-ascetic.mtg");
const GARDENS: &str = include_str!("../../../compliance/cases/sets/STH/volrath-s-gardens.mtg");
const EXARCH: &str = include_str!("../../../compliance/cases/sets/NPH/tormentor-exarch.mtg");
const WING: &str = include_str!("../../../compliance/cases/sets/NPH/wing-splicer.mtg");
const SENSOR: &str = include_str!("../../../compliance/cases/sets/NPH/sensor-splicer.mtg");
const MAUL: &str = include_str!("testdata/maul-splicer-legacy.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run_cases(cases: &[(String, bool, &[&str])]) {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Opposition",
        "Llanowar Behemoth",
        "Topan Ascetic",
        "Volrath's Gardens",
        "Tormentor Exarch",
        "Wing Splicer",
        "Gilded Sentinel",
        "Hill Giant",
        "Squire",
        "Sensor Splicer",
        "Maul Splicer",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let mut packs = std::collections::BTreeMap::new();
    for (index, (source, legal, facts)) in cases.iter().enumerate() {
        let input = parse_input(source, "tap-splicer-review.mtg").unwrap();
        let pack = packs
            .entry(CasePackCompiler::fixture_key(&input))
            .or_insert_with(|| compiler.compile_fixture(&input).unwrap())
            .clone();
        let input = elaborate_input(input, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let result = execute_fixture(fixture, &input)
            .unwrap_or_else(|error| panic!("case {index}: {error:?}\n{source}"));
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "case {index}: {:?}",
            result.report
        );
        assert_eq!(
            result.report.category == CaseCategory::Legal,
            *legal,
            "case {index}: {:?}",
            result.report
        );
        let preceding = if *legal {
            input.actions.len()
        } else {
            input.actions.len() - 1
        };
        assert!(
            result.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "case {index}: {:?}",
            result.report
        );
        if *legal {
            assert!(result.report.replay_checked);
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            for fact in *facts {
                assert!(
                    output.contains(fact),
                    "case {index}: missing {fact}: {output}"
                );
            }
        } else {
            assert_eq!(result.report.category, CaseCategory::Illegal);
        }
    }
}

pub(crate) fn tap_cost_accepts_self_and_new_creatures_but_rejects_ineligible_payments() {
    let mut cases = vec![];
    for (source, alias, power, toughness) in [
        (
            ASCETIC,
            "ascetic",
            "$ascetic.power = 3;",
            "$ascetic.toughness = 3;",
        ),
        (
            BEHEMOTH,
            "behemoth",
            "$behemoth.power = 5;",
            "$behemoth.toughness = 5;",
        ),
    ] {
        let action =
            format!("A activate ${alias} ability printed 1 choosing {{ sacrifice = ${alias}; }}");
        cases.push((
            with_actions(
                &source.replace("controlled_since = before_current_turn;", ""),
                &action,
            ),
            true,
            vec![power, toughness],
        ));
        let action =
            format!("A activate ${alias} ability printed 1 choosing {{ sacrifice = $helper; }}");
        for replacement in [
            "as $helper { owner = B; controller = B; zone = battlefield; }",
            "as $helper { owner = A; controller = A; zone = battlefield; tapped = true; }",
        ] {
            let source = source.replace(
                "as $helper { owner = A; controller = A; zone = battlefield; }",
                replacement,
            );
            cases.push((with_actions(&source, &action), false, vec![]));
        }
        cases.push((
            with_actions(
                &source.replace(
                    "card \"Willow Elf\" as $helper",
                    "card \"Urza's Bauble\" as $helper",
                ),
                &action,
            ),
            false,
            vec![],
        ));
        cases.push((
            with_actions(source, &format!("{action} {action}")),
            false,
            vec![],
        ));
    }
    run_cases(
        &cases
            .iter()
            .map(|(s, legal, facts)| (s.clone(), *legal, facts.as_slice()))
            .collect::<Vec<_>>(),
    );
}

pub(crate) fn opposition_targets_all_three_types_on_either_side_but_not_enchantments_or_players() {
    let mut cases = vec![(OPPOSITION.into(), true, &[][..])];
    cases.push((
        OPPOSITION.replace("owner = B; controller = B;", "owner = A; controller = A;"),
        true,
        &[],
    ));
    for target in ["$opposition", "B"] {
        cases.push((with_actions(OPPOSITION, &format!("A activate $opposition ability printed 1 targeting {target} choosing {{ sacrifice = $cost_source_artifact; }}")), false, &[]));
    }
    run_cases(&cases);
}

pub(crate) fn gardens_requires_mana_main_phase_controller_turn_and_empty_stack() {
    let mut cases = vec![(
        GARDENS.into(),
        true,
        &["A.life = 22;", "$cost.zone = battlefield;"][..],
    )];
    cases.push((GARDENS.replace("colorless: 2", "colorless: 1"), false, &[]));
    cases.push((
        GARDENS.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        ),
        false,
        &[],
    ));
    cases.push((
        GARDENS
            .replace("active = A;", "active = B;")
            .replace("upcoming = [B, A]", "upcoming = [A, B]"),
        false,
        &[],
    ));
    let source = GARDENS.replace("colorless: 2", "colorless: 4").replace(
        "mana A =",
        "card \"Willow Elf\" as $fresh { owner = A; controller = A; zone = battlefield; }\n  mana A =",
    );
    cases.push((with_actions(&source, "A activate $gardens ability printed 1 hold creating $pending choosing { sacrifice = $cost; }\n A activate $gardens ability printed 1 choosing { sacrifice = $fresh; }"), false, &[]));
    run_cases(&cases);
}

pub(crate) fn exarch_modes_change_only_the_chosen_stat_and_expire_at_cleanup() {
    let mut cases = vec![(
        EXARCH.into(),
        true,
        &[
            "$plus_target.power = 4;",
            "$plus_target.toughness = 2;",
            "$minus_target.power = 3;",
            "$minus_target.toughness = 1;",
        ][..],
    )];
    let source = EXARCH.replace("as $plus_target { owner = B; controller = B; zone = battlefield; }",
        "as $plus_target { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    let source = source.trim_end().strip_suffix('}').unwrap();
    let mut expiry = format!(
        "{source}\n A pass priority; B pass priority; A attack [$plus_target] at B hold; B block [];\n"
    );
    for _ in 0..5 {
        expiry.push_str("A pass priority; B pass priority;\n");
    }
    expiry.push('}');
    cases.push((
        expiry,
        true,
        &[
            "$plus_target.power = 2;",
            "$plus_target.toughness = 2;",
            "$minus_target.power = 3;",
            "$minus_target.toughness = 3;",
            "B.life = 16;",
        ],
    ));
    let lethal = EXARCH.replace(
        "as $minus_target {",
        "as $minus_target { counters = {\"-0/-1\": 1};",
    );
    cases.push((lethal, true, &["$minus_target.zone = B.graveyard;"]));
    run_cases(&cases);
}

pub(crate) fn wing_flying_filters_subtype_controller_and_expires_with_source() {
    let mut cases = vec![];
    let illegal = WING.replace("B block [];", "B block [$ground_blocker -> $old_golem];");
    cases.push((illegal, false, &[][..]));
    // A non-Golem gets no flying, so the same ground block succeeds.
    let golem = "\"Gilded Sentinel\" as $old_golem";
    assert!(WING.contains(golem), "canonical Golem fixture");
    cases.push((
        WING.replace(golem, "\"Hill Giant\" as $old_golem")
            .replace("B block [];", "B block [$ground_blocker -> $old_golem];"),
        true,
        &[],
    ));
    // An opponent's Golem cannot block the controller's flying Golem.
    let blocker = "\"Squire\" as $ground_blocker";
    assert!(WING.contains(blocker), "canonical ground blocker fixture");
    let source = WING
        .replace(blocker, "\"Gilded Sentinel\" as $ground_blocker")
        .replace("B block [];", "B block [$ground_blocker -> $old_golem];");
    cases.push((source, false, &[]));
    // A Golem's flying disappears when the grant's source leaves play.
    let source = WING.replace("definitions {", "definitions {\n card @bounce { name = \"Splicer Departure\"; types = [artifact]; oracle_text = \"{0}: Return target creature to its owner's hand.\"; }")
        .replace("mana A =", "card @bounce as $bounce { owner = A; controller = A; zone = battlefield; }\n mana A =")
        .replace("  A pass priority;\n  B pass priority;\n  A attack", "  A activate $bounce ability printed 1 targeting $wing hold;\n A pass priority; B pass priority;\n A attack")
        .replace("B block [];", "B block [$ground_blocker -> $old_golem];");
    cases.push((source, true, &["$wing.zone = A.hand;"]));
    run_cases(&cases);
}

pub(crate) fn sensor_vigilance_filters_subtype_and_controller() {
    // Existing Golems receive the grant; non-Golems and opposing Golems do not.
    let source = SENSOR
        .replace("active = A;", "active = B;")
        .replace("upcoming = [B, A]", "upcoming = [A, B]")
        .replace(
            "holder = A; started_with = A;",
            "holder = B; started_with = B;",
        )
        .replace(
            "as $sensor { owner = A; zone = hand; }",
            "as $sensor { owner = A; controller = A; zone = battlefield; }",
        )
        .replace(
            "as $old_golem { owner = A; controller = A;",
            "as $old_golem { owner = B; controller = B;",
        );
    run_cases(&[
        (
            SENSOR.into(),
            true,
            &["$old_golem.tapped = false;", "$non_golem.tapped = true;"],
        ),
        (
            with_actions(&source, "B attack [$old_golem] at A hold;"),
            true,
            &["$old_golem.tapped = true;"],
        ),
    ]);
}

pub(crate) fn maul_trample_requires_golem_subtype_and_living_source() {
    let mut cases = vec![(MAUL.into(), true, &["B.life = 18;"][..])];
    let no_assignment = MAUL.replace(
        "  A assign combat_damage from $old_golem = [$blocker: 1, B: 2];",
        "",
    );
    cases.push((
        no_assignment.replace(
            "subtypes = [phyrexian, golem];",
            "subtypes = [phyrexian, human];",
        ),
        true,
        &["B.life = 20;", "$blocker.zone = B.graveyard;"],
    ));
    let source = no_assignment.replace("definitions {", "definitions {\n card @bounce { name = \"Maul Departure\"; types = [artifact]; oracle_text = \"{0}: Return target creature to its owner's hand.\"; }")
        .replace("mana A =", "card @bounce as $bounce { owner = A; controller = A; zone = battlefield; }\n mana A =")
        .replace("  A pass priority;\n  B pass priority;\n  A attack", "  A activate $bounce ability printed 1 targeting $maul hold;\n A pass priority; B pass priority;\n A attack");
    cases.push((source, true, &["B.life = 20;", "$maul.zone = A.hand;"]));
    run_cases(&cases);
}

fn grant_haste(source: &str) -> String {
    source.replace("definitions {", "definitions {\n card @haste { name = \"Token Readiness\"; types = [enchantment]; oracle_text = \"Creatures you control have haste.\"; }")
        .replace("mana A =", "card @haste as $haste { owner = A; controller = A; zone = battlefield; }\n mana A =")
}

pub(crate) fn created_golems_receive_each_splicer_grant_immediately() {
    let wing = grant_haste(WING)
        .replace("A attack [$old_golem]", "A attack [$created_token_1]")
        .replace(
            "B block [];",
            "B block [$ground_blocker -> $created_token_1];",
        );
    let sensor = grant_haste(SENSOR).replace(
        "A attack [$old_golem, $non_golem]",
        "A attack [$created_token_1, $old_golem, $non_golem]",
    );
    let mut cases = vec![
        (wing, false, &[][..]),
        (
            sensor,
            true,
            &[
                "$created_token_1.tapped = false;",
                "$non_golem.tapped = true;",
            ],
        ),
    ];
    for token in ["$created_token_1", "$created_token_2"] {
        let source = grant_haste(MAUL)
            .replace("A attack [$old_golem]", &format!("A attack [{token}]"))
            .replace(" -> $old_golem]", &format!(" -> {token}]"))
            .replace(
                "combat_damage from $old_golem",
                &format!("combat_damage from {token}"),
            );
        cases.push((source, true, &["B.life = 18;"]));
    }
    run_cases(&cases);
}

pub(crate) fn exarch_requires_one_mode_and_a_creature_target_but_can_target_itself() {
    let mut cases = vec![];
    for mode in ["[]", "[1, 2]", "[3]"] {
        cases.push((
            with_actions(
                EXARCH,
                &format!(
                    "A cast $plus_exarch as $spell; A choose for $plus_exarch choice 0 = {mode};"
                ),
            ),
            false,
            &[][..],
        ));
    }
    cases.push((with_actions(EXARCH, "A cast $plus_exarch as $spell; A choose for $plus_exarch choice 0 = [1]; A choose for $plus_exarch choice 0 = B;"), false, &[]));
    cases.push((with_actions(EXARCH, "A cast $plus_exarch as $spell; A choose for $plus_exarch choice 0 = [1]; A choose for $plus_exarch choice 0 = $plus_exarch; A pass priority; B pass priority;"), true, &["$plus_exarch.power = 4;", "$plus_exarch.toughness = 2;"]));
    run_cases(&cases);
}

pub(crate) fn opposing_golems_do_not_gain_maul_trample() {
    let source = MAUL
        .replace("active = A;", "active = B;")
        .replace("upcoming = [B, A]", "upcoming = [A, B]")
        .replace(
            "holder = A; started_with = A;",
            "holder = B; started_with = B;",
        )
        .replace(
            "as $maul { owner = A; zone = hand; }",
            "as $maul { owner = A; controller = A; zone = battlefield; }",
        )
        .replace(
            "as $old_golem { owner = A; controller = A;",
            "as $old_golem { owner = B; controller = B;",
        )
        .replace(
            "as $blocker { owner = B; controller = B;",
            "as $blocker { owner = A; controller = A;",
        );
    run_cases(&[(
        with_actions(
            &source,
            "B attack [$old_golem] at A hold; A block [$blocker -> $old_golem];",
        ),
        true,
        &["A.life = 20;", "$blocker.zone = A.graveyard;"],
    )]);
}
