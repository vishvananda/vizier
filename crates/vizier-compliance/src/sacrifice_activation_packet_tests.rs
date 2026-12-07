//! Counterexamples execute the assigned catalog cards' Oracle programs.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const DRAKE: &str = include_str!("../../../compliance/cases/sets/PCY/spiketail-drake.mtg");
const DRAKELING: &str = include_str!("../../../compliance/cases/sets/TSP/spiketail-drakeling.mtg");
const GRIFFIN: &str = include_str!("../../../compliance/cases/sets/VIS/daraja-griffin.mtg");
// These mutations need exact local color and artifact types.
const GRIFFIN_MUTATION: &str = include_str!("testdata/daraja-griffin-mutation.mtg");
const CLERIC: &str = include_str!("../../../compliance/cases/sets/M19/remorseful-cleric.mtg");

fn session(names: &[&str]) -> impl FnMut(&str, &str, bool) -> String {
    let names = names
        .iter()
        .copied()
        .chain(["Plains", "Island", "Swamp", "Mountain", "Forest"])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).expect("catalog Oracle cards");
    let mut packs = std::collections::BTreeMap::new();
    move |source, actions, legal| {
        let header = source.split_once("actions {").expect("canonical case").0;
        let source = format!("{header}actions {{ {actions} }}");
        let parsed = parse_input(&source, "sacrifice-counterexample.mtg").expect("parse");
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).expect("compile"))
            .clone();
        let input = elaborate_input(parsed, &pack).expect("elaborate");
        let result = execute_fixture(build_fixture(&input, pack).expect("fixture"), &input)
            .unwrap_or_else(|error| panic!("{actions}: {error:?}"));
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{actions}: {:?}",
            result.report.diagnostic
        );
        let outcomes = &result.report.outcomes;
        assert!(!outcomes.is_empty());
        assert!(
            outcomes[..outcomes.len() - 1]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{actions}: {outcomes:?}"
        );
        assert_eq!(
            outcomes.last().unwrap().result(),
            if legal {
                ActionResult::Committed
            } else {
                ActionResult::Rejected
            }
        );
        if legal {
            assert!(result.report.replay_checked);
        }
        serialize_observation(
            &observe(&result, &input).unwrap_or_else(|error| panic!("{actions}: {error:?}")),
        )
        .expect("observation text")
    }
}

fn spiketail_payment_requires_the_exact_cost_and_spell_controller() {
    let mut run = session(&["Spiketail Drake", "Spiketail Drakeling", "Lightning Bolt"]);
    for (source, alias, amount) in [(DRAKE, "drake", 3), (DRAKELING, "drakeling", 2)] {
        let prefix = format!(
            "B cast \"Lightning Bolt\" as $bolt targeting A hold; B pass priority;
             A activate ${alias} ability printed 2 targeting $bolt creating $counter hold;
             A pass priority; B pass priority;"
        );
        let setup = |available| {
            source.replace(
                &format!("red: 2, colorless: {}", amount * 2),
                &format!("red: 1, colorless: {available}"),
            )
        };
        let output = run(&setup(amount), &format!("{prefix} B payment auto;"), true);
        assert!(output.contains("$bolt.zone = stack;"), "{output}");
        assert!(
            output.contains(&format!("${alias}.zone = A.graveyard;")),
            "{output}"
        );
        let output = run(
            &setup(amount - 1),
            &format!("{prefix} B payment auto;"),
            false,
        );
        assert!(output.contains("$bolt.zone = stack;"), "{output}");
        run(&setup(amount), &format!("{prefix} A payment auto;"), false);
        let output = run(&setup(amount), &format!("{prefix} B payment cancel;"), true);
        assert!(output.contains("$bolt.zone = B.graveyard;"), "{output}");
        assert!(output.contains("A.life = 20;"), "{output}");
        // Declining an ordinary counter payment must preserve the remaining mana.
        let output = run(
            source,
            &format!("{prefix} B payment cancel; B cast \"Lightning Bolt\" as $proof targeting A;"),
            true,
        );
        assert!(output.contains("A.life = 17;"), "{output}");
    }
}

fn daraja_griffin_enforces_black_creature_targets_and_pays_sacrifice_once() {
    let mut run = session(&["Daraja Griffin"]);
    run(
        GRIFFIN,
        "A activate $griffin ability printed 2 targeting $target;",
        true,
    );
    let source = GRIFFIN_MUTATION
        .replace("definitions {", "definitions { card @artifact { name = \"Generic Black Artifact\"; colors = [black]; types = [artifact]; }")
        .replace("state {", "state { card @artifact as $artifact { owner = B; controller = B; zone = battlefield; }");
    for target in ["$untouched", "$artifact", "A", "B", "$griffin"] {
        let output = run(
            &source,
            &format!("A activate $griffin ability printed 2 targeting {target};"),
            false,
        );
        assert!(output.contains("$griffin.zone = battlefield;"), "{output}");
        assert!(output.contains("$target.zone = battlefield;"), "{output}");
    }
    let own_multicolor = source
        .replace("colors = [black];", "colors = [black, green];")
        .replace(
            "as $target { owner = B; controller = B;",
            "as $target { owner = A; controller = A;",
        )
        .replace("controlled_since = before_current_turn;", "tapped = true;");
    let output = run(
        &own_multicolor,
        "A activate $griffin ability printed 2 targeting $target;",
        true,
    );
    assert!(output.contains("$target.zone = A.graveyard;"), "{output}");
    let output = run(
        &source,
        "A activate $griffin ability printed 2 targeting $target creating $destroy hold;
         A activate $griffin ability printed 2 targeting $target;",
        false,
    );
    assert!(output.contains("$griffin.zone = A.graveyard;"), "{output}");
    assert!(output.contains("$target.zone = battlefield;"), "{output}");
}

fn remorseful_cleric_targets_a_player_and_exiles_cards_present_at_resolution() {
    let mut run = session(&["Remorseful Cleric", "Grizzly Bears", "Lightning Bolt"]);
    for target in ["$first", "$cleric"] {
        let output = run(
            CLERIC,
            &format!("A activate $cleric ability printed 2 targeting {target};"),
            false,
        );
        assert!(output.contains("$cleric.zone = battlefield;"), "{output}");
        assert!(output.contains("$first.zone = B.graveyard;"), "{output}");
    }
    let source = CLERIC.replace("state {", "state { mana B = { red: 1 };");
    let output = run(
        &source,
        "A activate $cleric ability printed 2 targeting B hold; A pass priority;
         B cast \"Lightning Bolt\" as $added targeting A;
         A pass priority; B pass priority;",
        true,
    );
    for fact in [
        "$cleric.zone = A.graveyard;",
        "$first.zone = exile;",
        "$second.zone = exile;",
        "$added.zone = exile;",
        "$own_graveyard_card.zone = A.graveyard;",
        "A.life = 17;",
    ] {
        assert!(output.contains(fact), "{output}");
    }
}

fn every_assigned_flyer_rejects_ground_blockers() {
    let mut run = session(&[
        "Spiketail Drake",
        "Spiketail Drakeling",
        "Daraja Griffin",
        "Remorseful Cleric",
    ]);
    // The flying template's standalone case, with the generic flyer's placement then taken by each card.
    let template = vizier_compliance_core::template::expand_input(
        include_str!("testdata/foundation-03-combat-flying-rejects-ground-blocker-mutation.mtg"),
        None,
    )
    .expect("flying template");
    for name in [
        "Spiketail Drake",
        "Spiketail Drakeling",
        "Daraja Griffin",
        "Remorseful Cleric",
    ] {
        let source = template.replace(
            "card @flyer as $flyer",
            &format!("card \"{name}\" as $flyer"),
        );
        run(
            &source,
            "A attack [$flyer] at B hold; B block [$ground_blocker -> $flyer];",
            false,
        );
    }
}

pub(crate) fn assert_catalog_sacrifice_activation_contracts() {
    spiketail_payment_requires_the_exact_cost_and_spell_controller();
    daraja_griffin_enforces_black_creature_targets_and_pays_sacrifice_once();
    remorseful_cleric_targets_a_player_and_exiles_cards_present_at_resolution();
    every_assigned_flyer_rejects_ground_blockers();
}

#[test]
fn eaten_alive_colored_alternative_composes_with_drought() {
    let source: vizier_content_magic::CardSource =
        serde_json::from_str(include_str!("testdata/eaten-alive/source.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Eaten Alive", "Drought", "Balduvian Bears", "Swamp"],
        std::slice::from_ref(&source),
    )
    .unwrap();
    for (fixture, check) in [
        (
            include_str!("testdata/eaten-alive/mana.mtg"),
            include_str!("testdata/eaten-alive/mana.check"),
        ),
        (
            include_str!("testdata/eaten-alive/sacrifice.mtg"),
            include_str!("testdata/eaten-alive/sacrifice.check"),
        ),
    ] {
        crate::commander_foundation_tests::run_using(&compiler, fixture, check);
    }

    // Native rejects payment; PlayerView cannot bind an unoffered cast.
    let underpaid = include_bytes!("testdata/eaten-alive/underpaid.mtg").as_slice();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &[underpaid],
        std::slice::from_ref(&source),
    )
    .unwrap();
    let native = run(
        underpaid,
        "eaten-alive underpaid",
        crate::ExecutionPath::Native,
    );
    assert_eq!(native.code, 1);
    assert_eq!(native.output, b"cannot_pay");
    let recipient = run(
        underpaid,
        "eaten-alive underpaid",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(recipient.code, 1);
    let message = String::from_utf8_lossy(&recipient.output);
    assert!(
        message.starts_with("PlayerView action binding: InvalidAction; intent=Some(CastSpell"),
        "{message}"
    );
}

#[test]
fn hypothetical_sacrifice_alternatives_keep_damage_and_exile_replacement() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "generic alternative alongside a Swamp tax",
            include_bytes!("testdata/sacrifice-or-pay-tax-mana-original.mtg"),
            include_str!("testdata/sacrifice-or-pay-tax-mana-original.check"),
        ),
        (
            "separate sacrifices for independent costs",
            include_bytes!("testdata/sacrifice-or-pay-tax-sacrifice-original.mtg"),
            include_str!("testdata/sacrifice-or-pay-tax-sacrifice-original.check"),
        ),
    ]);
}
