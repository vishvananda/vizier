//! These eight cards compose existing keyword, targeted-damage, additional-cost
//! draw and counter-prevention shapes. Owners are the ordinary Oracle compiler,
//! `game::activate_ability`, damage, targeting and combat owners. The declared
//! set cases and their probes below cover initial views, issued payments,
//! source departure, discard, draw and resolution for both recipients, with
//! wire round trips and independent recipient roots. This is local evidence on
//! the job base; unified integration `PlayerView` admission remains unverified.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutionPath, build_fixture,
    elaborate_input, execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const SPARKMAGE: &str = include_str!("testdata/sets-WWK-cunning-sparkmage-mutation.mtg");
const SORCERER: &str = include_str!("testdata/sets-5DN-vulshok-sorcerer-mutation.mtg");
const FIREBRAND: &str = include_str!("testdata/fanatical-firebrand-probe.mtg");
const PROPHET: &str = include_str!("../../../compliance/cases/sets/AVR/mad-prophet.mtg");
const KNIGHT: &str = include_str!("../../../compliance/cases/sets/SOS/charging-strifeknight.mtg");
const SIMULACRUM: &str = include_str!("testdata/sets-MH3-sarpadian-simulacrum-mutation.mtg");
const BIG_BEAR: &str = include_str!("../../../compliance/cases/sets/HOB/gigantic-big-bear.mtg");
const LARGE_BEAR: &str = include_str!("../../../compliance/cases/sets/HOB/large-bear.mtg");
const PATHS: [ExecutionPath; 2] = [ExecutionPath::Native, ExecutionPath::PlayerView];

fn actions(source: &str) -> &str {
    source
        .split_once("actions {")
        .unwrap()
        .1
        .trim_end()
        .trim_end_matches('}')
}

fn session(names: &[&str]) -> impl FnMut(&str, &str, ExecutionPath, bool) -> String + use<> {
    let names = names
        .iter()
        .copied()
        .chain(["Mountain", "Forest"])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, commands, path, legal| {
        let header = source.split_once("actions {").unwrap().0;
        let source = format!("{header}actions {{ {commands} }}");
        let source = if matches!(path, ExecutionPath::PlayerView) {
            source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ")
        } else {
            source
        };
        let parsed = parse_input(&source, "haste-card-probe.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        // Recipient admission may refuse the final illegal command earlier
        // than the native rules diagnostic. Prove the entire prefix first.
        let prefix = if !legal && matches!(path, ExecutionPath::PlayerView) {
            let mut prefix_input = input.clone();
            prefix_input.actions.pop();
            let prefix = execute_fixture_with_path(
                build_fixture(&input, pack.clone()).unwrap(),
                &prefix_input,
                path,
            )
            .unwrap();
            assert_eq!(
                prefix.report.category,
                CaseCategory::Legal,
                "{:?}",
                prefix.report
            );
            assert_eq!(prefix.report.outcomes.len(), prefix_input.actions.len());
            assert!(prefix.report.replay_checked);
            Some(serialize_observation(&observe(&prefix, &prefix_input).unwrap()).unwrap())
        } else {
            None
        };
        let result =
            match execute_fixture_with_path(build_fixture(&input, pack).unwrap(), &input, path) {
                Ok(result) => result,
                Err(error) => {
                    assert!(!legal, "{commands}: {error}");
                    assert_eq!(
                        error.kind(),
                        ComplianceErrorKind::RecipientRejected,
                        "{commands}: {error}"
                    );
                    return prefix.expect("recipient refusal requires a successful prefix");
                }
            };
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{commands}: {:?}",
            result.report
        );
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{commands}: {:?}",
            result.report
        );
        let accepted = input.actions.len() - usize::from(!legal);
        assert!(
            result.report.outcomes[..accepted]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{commands}: {:?}",
            result.report
        );
        if legal {
            assert!(result.report.replay_checked);
        } else {
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
        }
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    }
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

fn verify_pinger(name: &str, source: &str, stem: &str, sacrificed: bool) {
    let mut run = session(&[name, "Murder"]);
    let cast = format!("A cast ${stem}_creature;");
    let activate = format!("A activate ${stem}_creature ability printed 2 targeting $creature;");
    let payment_fact = if sacrificed {
        format!("${stem}_creature.zone = A.graveyard;")
    } else {
        format!("${stem}_creature.tapped = true;")
    };
    for path in PATHS {
        facts(
            &run(source, actions(source), path, true),
            &[
                "$creature.damage = 1;",
                "$walker.counter[\"loyalty\"] = 6;",
                "$attacker.tapped = true;",
                &payment_fact,
            ],
        );
        facts(
            &run(
                source,
                &format!("{cast} {activate} {activate}"),
                path,
                false,
            ),
            &["$creature.damage = 1;", &payment_fact],
        );
        let held = activate.replace(';', " creating $damage hold;");
        facts(
            &run(source, &format!("{cast} {held}"), path, true),
            &[
                "$creature.damage = 0;",
                &payment_fact,
                "$damage.zone = stack;",
            ],
        );
        // A noncreature artifact is never an "any target" recipient.
        let wrong = source.replace(
            "card \"Staunch Shieldmate\" as $creature",
            "card \"Urza's Bauble\" as $creature",
        );
        run(&wrong, &format!("{cast} {activate}"), path, false);
        // Damage is still dealt after a surviving pinger leaves the battlefield.
        if !sacrificed {
            let departed = source.replace("mana A = {", "mana A = { black: 2,");
            let commands = format!(
                "{cast} {held} A cast \"Murder\" as $removal targeting ${stem}_creature; A pass priority; B pass priority;"
            );
            facts(
                &run(&departed, &commands, path, true),
                &[
                    "$creature.damage = 1;",
                    &format!("${stem}_creature.zone = A.graveyard;"),
                ],
            );
        }
    }
}

pub(crate) fn sparkmage_covers_all_targets_and_cannot_reuse_tap_cost() {
    verify_pinger("Cunning Sparkmage", SPARKMAGE, "sparkmage", false);
}

pub(crate) fn sorcerer_covers_all_targets_and_cannot_reuse_tap_cost() {
    verify_pinger("Vulshok Sorcerer", SORCERER, "sorcerer", false);
}

pub(crate) fn firebrand_covers_all_targets_and_cannot_reuse_sacrifice_cost() {
    verify_pinger("Fanatical Firebrand", FIREBRAND, "firebrand", true);
}

pub(crate) fn hasty_looters_discard_the_chosen_card_before_drawing() {
    let mut run = session(&["Mad Prophet", "Charging Strifeknight"]);
    for (source, alias) in [(PROPHET, "prophet"), (KNIGHT, "strifeknight")] {
        let cast = format!("A cast ${alias};");
        let activate =
            format!("A activate ${alias} ability printed 2 choosing {{ discard = $discard; }};");
        for path in PATHS {
            facts(
                &run(source, actions(source), path, true),
                &[
                    "$discard.zone = A.graveyard;",
                    "$kept.zone = A.hand;",
                    "$draw.zone = A.hand;",
                ],
            );
            let held = activate.replace(" choosing", " creating $draw_ability hold choosing");
            facts(
                &run(source, &format!("{cast} {held}"), path, true),
                &[
                    "$discard.zone = A.graveyard;",
                    "$draw.zone = A.library;",
                    &format!("${alias}.tapped = true;"),
                ],
            );
            facts(
                &run(
                    source,
                    &format!("{cast} {activate} {activate}"),
                    path,
                    false,
                ),
                &["$draw.zone = A.hand;"],
            );
            // The player can choose a different card, but never a library card
            // or an opponent's card as the additional cost.
            facts(
                &run(
                    source,
                    &format!("{cast} {}", activate.replace("$discard", "$kept")),
                    path,
                    true,
                ),
                &["$kept.zone = A.graveyard;", "$discard.zone = A.hand;"],
            );
            run(
                source,
                &format!("{cast} {}", activate.replace("$discard", "$draw")),
                path,
                false,
            );
            let opposing = source.replace(
                "as $discard { owner = A; zone = A.hand;",
                "as $discard { owner = B; zone = B.hand;",
            );
            run(&opposing, &format!("{cast} {activate}"), path, false);
            let empty = source
                .replace("zone = A.hand;", "zone = A.graveyard;")
                .replace(
                    &format!("as ${alias} {{ owner = A; controller = A; zone = A.graveyard;"),
                    &format!("as ${alias} {{ owner = A; controller = A; zone = A.hand;"),
                );
            run(
                &empty,
                &format!("{cast} A activate ${alias} ability printed 2;"),
                path,
                false,
            );
        }
    }
}

pub(crate) fn simulacrum_pays_exact_mana_and_sacrifices_for_creature_only_damage() {
    let mut run = session(&["Sarpadian Simulacrum", "Jace Beleren"]);
    let cast = "A cast $simulacrum; A cast $attacker;";
    let activate = "A activate $simulacrum ability printed 2 targeting $target;";
    for path in PATHS {
        facts(
            &run(SIMULACRUM, actions(SIMULACRUM), path, true),
            &[
                "$target.damage = 4;",
                "$simulacrum.zone = A.graveyard;",
                "B.life = 19;",
            ],
        );
        let held = activate.replace(';', " creating $damage hold;");
        facts(
            &run(SIMULACRUM, &format!("{cast} {held}"), path, true),
            &[
                "$target.damage = 0;",
                "$simulacrum.zone = A.graveyard;",
                "$damage.zone = stack;",
            ],
        );
        facts(
            &run(
                SIMULACRUM,
                &format!("{cast} {activate} {activate}"),
                path,
                false,
            ),
            &["$target.damage = 4;"],
        );
        for payment in ["red: 2, colorless: 4", "red: 3, colorless: 2"] {
            let short = SIMULACRUM.replace("red: 3, colorless: 3", payment);
            facts(
                &run(&short, &format!("{cast} {activate}"), path, false),
                &["$simulacrum.zone = battlefield;", "$target.damage = 0;"],
            );
        }
        for target in ["A", "B", "$walker"] {
            let source = SIMULACRUM.replace(
                "state {",
                "state {\n  card \"Jace Beleren\" as $walker { owner = B; controller = B; zone = battlefield; counters = {\"loyalty\": 7}; }",
            );
            run(
                &source,
                &format!("{cast} {}", activate.replace("$target", target)),
                path,
                false,
            );
        }
        // Self-sacrifice has no tap symbol: being tapped does not stop it.
        // The activation is after the attack, so it is paid from lands.
        let lands = crate::script_permanents::named("A", "Mountain", "a_mountain", 1..=4);
        facts(
            &run(
                &SIMULACRUM.replacen("state {", &format!("state {{{lands}"), 1),
                &format!("{cast} A attack [$simulacrum] at B; {activate}"),
                path,
                true,
            ),
            &[
                "$simulacrum.zone = A.graveyard;",
                "$target.damage = 4;",
                "B.life = 19;",
            ],
        );
    }
}

pub(crate) fn bears_prove_hexproof_uncounterability_reach_trample_and_haste() {
    let mut run = session(&[
        "Gigantic Big Bear",
        "Large Bear",
        "Murder",
        "Rod of Ruin",
        "Balduvian Bears",
        "Swamp",
    ]);
    // Declared mana ends with the main phase, so a payment after the attack
    // taps lands.
    let swamps = |player: &str| crate::script_permanents::named(player, "Swamp", "swamp", 1..=3);
    let removal = "  B cast \"Murder\" as $removal targeting $bear;";
    let prefix = actions(BIG_BEAR).replace(removal, "");
    for path in PATHS {
        facts(
            &run(BIG_BEAR, &prefix, path, true),
            &[
                "$bear.zone = battlefield;",
                "$counterspell.zone = B.graveyard;",
                "B.life = 10;",
            ],
        );
        run(BIG_BEAR, actions(BIG_BEAR), path, false);
        // Hexproof permits the controller's spell, unlike shroud.
        let own = actions(BIG_BEAR).replace(
            &format!("  A pass priority;\n{removal}"),
            "  A cast \"Murder\" as $removal targeting $bear;",
        );
        let paid = BIG_BEAR.replace("state {", &format!("state {{ {}", swamps("A")));
        facts(
            &run(&paid, &own, path, true),
            &["$bear.zone = A.graveyard;", "B.life = 10;"],
        );
        // An opposing ability is forbidden too; an ordinary creature remains targetable.
        let ability = BIG_BEAR.replace("state {", "state { card \"Rod of Ruin\" as $pinger { owner = B; controller = B; zone = battlefield; } card \"Large Bear\" as $ordinary { owner = A; controller = A; zone = battlefield; }")
            .replace("state {", &format!("state {{ {}", swamps("B")));
        let probe = actions(BIG_BEAR).replace(
            removal,
            "  B activate $pinger ability printed 1 targeting $bear;",
        );
        run(&ability, &probe, path, false);
        facts(
            &run(
                &ability,
                &probe.replace("targeting $bear;", "targeting $ordinary;"),
                path,
                true,
            ),
            &["$ordinary.damage = 1;"],
        );
        facts(
            &run(LARGE_BEAR, actions(LARGE_BEAR), path, true),
            &[
                "$reacher.damage = 1;",
                "$flyer.zone = A.graveyard;",
                "B.life = 16;",
            ],
        );
        let overtrample = actions(LARGE_BEAR).replace("[$blocker: 1, B: 4]", "[$blocker: 0, B: 5]");
        run(LARGE_BEAR, &overtrample, path, false);
        let no_reach = LARGE_BEAR.replace(
            "card \"Large Bear\" as $reacher",
            "card \"Balduvian Bears\" as $reacher",
        );
        let before_assignment = actions(&no_reach)
            .split("  A assign combat_damage")
            .next()
            .unwrap();
        run(&no_reach, before_assignment, path, false);
    }
}
