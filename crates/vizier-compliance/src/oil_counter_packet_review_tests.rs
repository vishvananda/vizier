//! Recipient impact: existing entry-counter replacements, source-counter and
//! discard costs, temporary keywords/pumps and source-death token creation.
//! Shared owners are `vizier-engine::counter`, the activation cost evaluator,
//! continuous-effect expiration and the ordinary zone/trigger procedures.
//! Positive set.ONE.{tamiyo-s-immobilizer,incubation-sac,bladed-ambassador,
//! furnace-strider,predation-steward,axiom-engraver}, set.FDN.infestation-sage
//! and set.PC2.brindle-shoat cases cover entry, payment and resolution.
//! Negative cost, timing, target and exile scenarios below use those same
//! parsed cards. No representation or visibility shape changes. Recipient
//! support remains unverified on this lane; native replay is not admission.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($name:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $name, ".mtg"))
    };
}

const OIL: [(&str, &str); 6] = [
    (source!("ONE/tamiyo-s-immobilizer"), "Tamiyo's Immobilizer"),
    (source!("ONE/incubation-sac"), "Incubation Sac"),
    (source!("ONE/bladed-ambassador"), "Bladed Ambassador"),
    (source!("ONE/furnace-strider"), "Furnace Strider"),
    (source!("ONE/predation-steward"), "Predation Steward"),
    (source!("ONE/axiom-engraver"), "Axiom Engraver"),
];

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Tamiyo's Immobilizer",
            "Incubation Sac",
            "Bladed Ambassador",
            "Furnace Strider",
            "Predation Steward",
            "Axiom Engraver",
            "Infestation Sage",
            "Brindle Shoat",
            "Murder",
            "Swords to Plowshares",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn scenario(source: &str, state: &str, actions: &str) -> String {
    let header = source.split_once("state {").unwrap().0;
    format!("{header}state {{ {state} }}\nactions {{ {actions} }}")
}

fn run(source: &str, legal: bool) -> String {
    let parsed = parse_input(source, "oil-counter-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut fixture = build_fixture(&input, pack).unwrap();
    fixture
        .engine
        .set_execution_mode(vizier_magic::ExecutionMode::Checked);
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        if legal {
            CaseCategory::Legal
        } else {
            CaseCategory::Illegal
        },
        "{source}\n{:?}",
        executed.report
    );
    assert_eq!(
        executed.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        executed.report
    );
    let prior = input.actions.len() - usize::from(!legal);
    assert!(
        executed.report.outcomes[..prior]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{source}\n{:?}",
        executed.report
    );
    if !legal {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        return String::new();
    }
    assert!(executed.report.replay_checked);
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn facts(output: &str, expected: &str) {
    for fact in expected.lines().filter(|line| !line.is_empty()) {
        if let Some(key) = fact.strip_suffix(" = absent;") {
            assert!(
                !output
                    .lines()
                    .any(|line| line.starts_with(&format!("{key} = "))),
                "expected absent {key}: {output}"
            );
            continue;
        }
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn oil_cards_match_their_full_canonical_cases() {
    let checks = [
        include_str!("../../../compliance/cases/sets/ONE/tamiyo-s-immobilizer.check"),
        include_str!("../../../compliance/cases/sets/ONE/incubation-sac.check"),
        include_str!("../../../compliance/cases/sets/ONE/bladed-ambassador.check"),
        include_str!("../../../compliance/cases/sets/ONE/furnace-strider.check"),
        include_str!("../../../compliance/cases/sets/ONE/predation-steward.check"),
        include_str!("../../../compliance/cases/sets/ONE/axiom-engraver.check"),
    ];
    for ((source, _), check) in OIL.iter().zip(checks) {
        facts(&run(source, true), check);
    }
    // The final graveyard observation has lost all counters. Observe the live
    // object too, so entry with one counter and payment of exactly one are proved.
    let ambassador = OIL[2].0.split_once("  A attack [] at B;").unwrap().0;
    facts(
        &run(&format!("{ambassador}}}"), true),
        "$subject.zone = battlefield;\n$subject.counter[\"oil\"] = absent;\nstack.objects = [];",
    );
}

fn activation(index: usize) -> &'static str {
    match index {
        0 | 3 | 4 => "A activate $source ability printed 2 targeting $target;",
        1 | 2 => "A activate $source ability printed 2;",
        5 => "A activate $source ability printed 2 choosing { discard = $discard; };",
        _ => unreachable!("six assigned oil cards"),
    }
}

fn activation_state(name: &str, source_facts: &str, mana: u8) -> String {
    format!(
        r#"
      mana A = {{ green: {mana} }};
      card "{name}" as $source {{ owner = A; controller = A; zone = battlefield; {source_facts} }}
      card "Predation Steward" as $target {{ owner = A; controller = A; zone = battlefield; }}
      card "Mountain" as $discard {{ owner = A; zone = hand; }}
      card "Forest" as $draw {{ owner = A; zone = library; }}
    "#
    )
}

pub(crate) fn every_oil_activation_requires_its_counter_and_repeated_activations_spend_it() {
    for (index, (source, name)) in OIL.iter().enumerate() {
        let state = activation_state(name, "controlled_since = before_current_turn;", 8);
        run(&scenario(source, &state, activation(index)), false);
    }
    for index in [2, 3] {
        let (source, name) = OIL[index];
        let state = activation_state(name, "counters = {\"oil\": 1};", 2);
        let action = activation(index);
        run(
            &scenario(source, &state, &format!("{action} {action}")),
            false,
        );
    }
}

pub(crate) fn tap_costs_require_untapped_ready_sources_and_paid_costs_require_enough_mana() {
    for index in [0, 1, 4, 5] {
        let (source, name) = OIL[index];
        let state = activation_state(
            name,
            "controlled_since = before_current_turn; tapped = true; counters = {\"oil\": 2};",
            8,
        );
        run(&scenario(source, &state, activation(index)), false);
    }
    for index in [4, 5] {
        let (source, name) = OIL[index];
        let state = activation_state(name, "", 8)
            .replace(
                "as $source { owner = A; controller = A; zone = battlefield;",
                "as $source { owner = A; zone = hand;",
            )
            .replace("green: 8", "green: 8, red: 1");
        run(
            &scenario(
                source,
                &state,
                &format!("A cast $source; {}", activation(index)),
            ),
            false,
        );
    }
    for (index, mana) in [(1, 3), (2, 0), (4, 2)] {
        let (source, name) = OIL[index];
        let state = activation_state(
            name,
            "controlled_since = before_current_turn; counters = {\"oil\": 2};",
            mana,
        );
        run(&scenario(source, &state, activation(index)), false);
    }
}

pub(crate) fn sac_and_steward_require_sorcery_timing_including_an_empty_stack() {
    for index in [1, 4] {
        let (source, name) = OIL[index];
        let base = activation_state(
            name,
            "controlled_since = before_current_turn; counters = {\"oil\": 2};",
            8,
        );
        for turn in [
            "turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; } priority { holder = A; started_with = A; passed = []; }",
            "turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; } priority { holder = A; started_with = B; passed = [B]; }",
        ] {
            run(
                &scenario(source, &format!("{turn} {base}"), activation(index)),
                false,
            );
        }
        let state = format!("{base} card \"{name}\" as $entry {{ owner = A; zone = hand; }}");
        run(
            &scenario(
                source,
                &state,
                &format!("A cast $entry hold; {}", activation(index)),
            ),
            false,
        );
    }
}

pub(crate) fn target_domains_and_discard_costs_are_enforced() {
    for index in [0, 3] {
        let (source, name) = OIL[index];
        let state = activation_state(
            name,
            "controlled_since = before_current_turn; counters = {\"oil\": 2};",
            8,
        )
        .replace(
            "card \"Predation Steward\" as $target",
            "card \"Forest\" as $target",
        );
        run(&scenario(source, &state, activation(index)), false);
    }
    let state = activation_state("Furnace Strider", "counters = {\"oil\": 2};", 8).replace(
        "as $target { owner = A; controller = A;",
        "as $target { owner = B; controller = B;",
    );
    run(&scenario(OIL[3].0, &state, activation(3)), false);
    let state = activation_state(
        "Predation Steward",
        "controlled_since = before_current_turn; counters = {\"oil\": 2};",
        3,
    )
    .replace(
        "as $target { owner = A; controller = A;",
        "as $target { owner = B; controller = B;",
    );
    facts(
        &run(&scenario(OIL[4].0, &state, activation(4)), true),
        "$target.power = 4;\n$target.toughness = 4;\n$source.counter[\"oil\"] = 1;",
    );
    let state = activation_state(
        "Axiom Engraver",
        "controlled_since = before_current_turn; counters = {\"oil\": 2};",
        0,
    )
    .replace(
        "as $discard { owner = A; zone = hand;",
        "as $discard { owner = A; zone = graveyard;",
    );
    run(&scenario(OIL[5].0, &state, activation(5)), false);
}

pub(crate) fn oil_and_discard_costs_commit_before_ability_resolution() {
    let state = activation_state(
        "Axiom Engraver",
        "controlled_since = before_current_turn; counters = {\"oil\": 2};",
        0,
    );
    let action = activation(5).replace(" choosing", " hold choosing");
    facts(
        &run(&scenario(OIL[5].0, &state, &action), true),
        "$source.counter[\"oil\"] = 1;\n$source.tapped = true;\n$discard.zone = A.graveyard;\n$draw.zone = A.library;\nA.hand.objects = [];",
    );
}

pub(crate) fn death_tokens_have_their_declared_characteristics_and_exile_does_not_trigger() {
    facts(
        &run(
            include_str!(
                "../../../compliance/cases/foundation/05-effects/source-death-creates-defined-token.mtg"
            ),
            true,
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/source-death-creates-defined-token.check"
        ),
    );
    for (source, check, survivors) in [
        (
            source!("FDN/infestation-sage"),
            include_str!("../../../compliance/cases/sets/FDN/infestation-sage.check"),
            "battlefield.objects = [$flyer];",
        ),
        (
            source!("PC2/brindle-shoat"),
            include_str!("../../../compliance/cases/sets/PC2/brindle-shoat.check"),
            "battlefield.objects = [];",
        ),
    ] {
        facts(&run(source, true), check);
        let exile = source.replace("black: 2, colorless: 1", "white: 1");
        let state = exile.split_once("actions {").unwrap().0;
        let exile = format!(
            "{state} actions {{ A cast \"Swords to Plowshares\" as $destroy targeting $subject; }}"
        );
        facts(
            &run(&exile, true),
            &format!("$subject.zone = exile;\n{survivors}\nstack.objects = [];"),
        );
    }
}
