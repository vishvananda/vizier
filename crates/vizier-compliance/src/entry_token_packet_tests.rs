//! Recipient impact: these cards compose existing source-entry triggers and defined
//! token creation, with hexproof, lifelink and sacrifice-for-colorless-mana leaves.
//! The shared production owners are `compiler_triggers`, `token_creation` and the
//! targeting/mana evaluators. No representation or continuation shape changes.
//! Positive proof is the seven assigned set cases; negative proof below exercises
//! set.RIX.jungleborn-pioneer's token against opponent spells and abilities.
//! Native evidence only; recipient admission is unverified without an exact report
//! from the unified integration checkout.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const PIONEER: &str = include_str!("../../../compliance/cases/sets/RIX/jungleborn-pioneer.mtg");
const INVADER: &str = include_str!("../../../compliance/cases/sets/ROE/nest-invader.mtg");

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, expected: CaseCategory) -> String {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Jungleborn Pioneer",
            "Prodigal Sorcerer",
            "Twiddle",
            "Nest Invader",
            "Craw Wurm",
            "Spatial Contortion",
            "Reach Through Mists",
            "Urza's Bauble",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    });
    let parsed = parse_input(source, "entry-token-counterexample.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, expected, "{:?}", result.report);
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let preceding = input.actions.len() - usize::from(expected == CaseCategory::Illegal);
    assert!(
        result.report.outcomes[..preceding]
            .iter()
            .all(|outcome| matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )),
        "{:?}",
        result.report
    );
    if expected == CaseCategory::Illegal {
        assert_eq!(
            result.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
        assert!(!matches!(
            result.report.diagnostic.as_deref(),
            Some("no_priority" | "priority_unavailable")
        ));
    } else {
        assert!(result.report.replay_checked);
    }
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn pioneer_token_hexproof_rejects_opponent_spell_and_ability() {
    for action in [
        "B cast $opponent_spell targeting $created_token_1;",
        "B activate $opponent_ability ability printed 1 targeting $created_token_1;",
    ] {
        let output = run(
            &actions(
                PIONEER,
                &format!("A cast $entry; A pass priority; {action}"),
            ),
            CaseCategory::Illegal,
        );
        for fact in [
            "$created_token_1.zone = battlefield;",
            "$created_token_1.power = 1;",
            "$created_token_1.toughness = 1;",
        ] {
            assert!(output.lines().any(|line| line == fact), "{output}");
        }
    }
    // Control, rather than ownership, determines who can target a hexproof token.
    let friendly = PIONEER.replace("controller = B;", "controller = A;");
    run(
        &actions(
            &friendly,
            "A cast $entry; A activate $opponent_ability ability printed 1 targeting $created_token_1;",
        ),
        CaseCategory::Legal,
    );
}

fn entry_token_waits_for_entry_and_trigger_resolution() {
    let output = run(
        &actions(PIONEER, "A cast $entry hold;"),
        CaseCategory::Legal,
    );
    assert!(!output.contains("$created_token_1"), "{output}");
    let output = run(
        &actions(
            PIONEER,
            "A cast $entry hold; A pass priority; B pass priority;",
        ),
        CaseCategory::Legal,
    );
    assert!(output.contains("$entry.zone = battlefield;"), "{output}");
    assert!(!output.contains("$created_token_1"), "{output}");
    let output = run(
        &actions(
            PIONEER,
            "A cast $entry hold; A pass priority; B pass priority; A pass priority; B pass priority;",
        ),
        CaseCategory::Legal,
    );
    assert!(
        output.contains("$created_token_1.zone = battlefield;"),
        "{output}"
    );
}

fn spawn_colorless_payment_requires_sacrifice_and_consumes_one_instance() {
    run(INVADER, CaseCategory::Legal);
    // With the explicit activation omitted, automatic payment must sacrifice a
    // Spawn as well: no other source can produce the required {C}.
    let automatic = include_str!("testdata/nest-invader-mana-review.mtg")
        .replace("  A activate $created_token_1 ability printed 1;\n", "");
    let output = run(&automatic, CaseCategory::Legal);
    assert!(
        output.contains("battlefield.objects = [$created_token_1, $entry_one, $entry_two];"),
        "{output}"
    );
}

pub(crate) fn assert_entry_token_contract() {
    pioneer_token_hexproof_rejects_opponent_spell_and_ability();
    entry_token_waits_for_entry_and_trigger_resolution();
    spawn_colorless_payment_requires_sacrifice_and_consumes_one_instance();
}

mod reviewed {
    // Review of existing Oracle compositions, with no new recipient representation.
    // Owners: `compiler_triggers`, `compiler_activated`, `token_creation` and the existing
    // mana payment, behold and combat owners. Positive/negative foundation proof:
    // `fog_prevents_combat_damage/combat_prevention_expires_at_cleanup`, behold's
    // `controlled_elf/revealed_merfolk/wrong_subtype/foreign_permanent`, combat's
    // `flying_blocks_flying/flying_rejects_ground_blocker`, and mana's
    // `improvise_artifacts_pay_generic/improvise_no_double_use`. IDs have the
    // foundation.effects, foundation.behold, foundation.combat and foundation.mana
    // prefixes respectively. Native proof does not establish recipient admission;
    // recipient support is unverified pending an exact integration report.

    use crate::{
        CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
        execute_fixture, observe, parse_input, serialize_observation,
    };

    const CAPTAIN: &str = include_str!("testdata/knight-captain-of-eos-probe.mtg");
    const PRIEST: &str =
        include_str!("../../../compliance/cases/sets/ORI/priest-of-the-blood-rite.mtg");
    const BREAKER: &str = include_str!("../../../compliance/cases/sets/AER/barricade-breaker.mtg");
    const ASPIRANT: &str =
        include_str!("../../../compliance/cases/sets/ECL/kinsbaile-aspirant.mtg");
    const COHORT: &str = include_str!("../../../compliance/cases/sets/MH1/irregular-cohort.mtg");
    // These probes mutate the original hypothetical behold subtype.
    const COHORT_PROBE: &str = include_str!("testdata/irregular-cohort-synthetic-behold.mtg");
    const MERROW: &str = include_str!("../../../compliance/cases/sets/ECL/merrow-skyswimmer.mtg");
    const BRISTLEBACK: &str =
        include_str!("../../../compliance/cases/sets/LCI/nurturing-bristleback.mtg");
    const QUEEN: &str = include_str!("../../../compliance/cases/sets/CMD/hornet-queen.mtg");

    fn replace_fixture_once(source: &str, original: &str, replacement: &str) -> String {
        assert_eq!(
            source.matches(original).count(),
            1,
            "fixture mutation anchor"
        );
        source.replacen(original, replacement, 1)
    }

    fn run(source: &str, legal: bool) -> ExecutedFixture {
        static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
        let compiler = COMPILER.get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Knight-Captain of Eos",
                "Grizzly Bears",
                "Barbarian Horde",
                "Fell",
                "Priest of the Blood Rite",
                "Barricade Breaker",
                "Kinsbaile Aspirant",
                "Irregular Cohort",
                "Merrow Skyswimmer",
                "Merfolk of the Pearl Trident",
                "Eager Cadet",
                "Raging Goblin",
                "Unnatural Speed",
                "Valiant Guard",
                "Nurturing Bristleback",
                "Hornet Queen",
                "Lightning Bolt",
                "Urza's Bauble",
                "Seal of Cleansing",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ])
            .unwrap()
        });
        let parsed = parse_input(source, "entry-token-review.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(
            executed.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{:?}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            executed.report
        );
        let preceding = input.actions.len() - usize::from(!legal);
        assert!(
            executed.report.outcomes[..preceding].iter().all(|outcome| {
                matches!(
                    outcome.result(),
                    vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                        | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
                )
            }),
            "{:?}",
            executed.report
        );
        if legal {
            assert!(executed.report.replay_checked);
        }
        executed
    }

    fn observation(source: &str) -> String {
        let executed = run(source, true);
        let parsed = parse_input(source, "entry-token-review.mtg").unwrap();
        let input = elaborate_input(parsed, executed.fixture.engine.card_pack()).unwrap();
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
    }

    fn facts(source: &str, expected: &[&str]) {
        let output = observation(source);
        for fact in expected {
            assert!(
                output.lines().any(|line| line == *fact),
                "missing {fact}: {output}"
            );
        }
    }

    fn actions(source: &str, replacement: &str) -> String {
        format!(
            "{}actions {{\n{replacement}\n}}\n",
            source.split_once("actions {").unwrap().0
        )
    }

    fn ending(source: &str) -> String {
        source.replace(
            "phase = precombat_main; step = none;",
            "phase = ending; step = end;",
        )
    }

    pub(crate) fn captain_requires_own_soldier_and_white_mana_and_shield_expires() {
        let token_cost = CAPTAIN.replace("sacrifice = $sacrificed", "sacrifice = $created_token_1");
        let output = observation(&token_cost);
        assert!(
            output.contains("$sacrificed.zone = battlefield;"),
            "{output}"
        );
        assert!(output.contains("B.life = 17;"), "{output}");
        // Observations number the surviving generated objects afresh after the
        // sacrificed token ceases to exist; check the count rather than that alias.
        assert_eq!(
            output
                .lines()
                .filter(|line| {
                    line.starts_with("$created_token_") && line.ends_with(".zone = battlefield;")
                })
                .count(),
            1,
            "{output}"
        );
        let activation = actions(
            CAPTAIN,
            "A cast $captain;\nA activate $captain ability printed 2 choosing { sacrifice = $sacrificed; };",
        );
        run(
            &activation.replace(
                "card \"Capital Guard\" as $sacrificed",
                "card \"Grizzly Bears\" as $sacrificed",
            ),
            false,
        );
        run(
            &activation.replace(
                "as $sacrificed { owner = A; controller = A;",
                "as $sacrificed { owner = B; controller = B;",
            ),
            false,
        );
        run(
            &activation.replace(
                "white: 2, colorless: 4, red: 1",
                "white: 1, colorless: 5, red: 1",
            ),
            false,
        );
        let end = ending(&actions(CAPTAIN, "A activate $captain ability printed 2 choosing { sacrifice = $sacrificed; };\nA pass priority;\nB pass priority;\nB attack [$next] at A;"))
        .replace("as $captain { owner = A; zone = hand;", "as $captain { owner = A; controller = A; zone = battlefield;")
        .replace("state {", "state {\n  card \"Barbarian Horde\" as $next { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }\n  card \"Island\" as $draw { owner = B; zone = library; }");
        facts(&end, &["A.life = 17;", "$sacrificed.zone = A.graveyard;"]);
        // A source departure does not revoke a resolved shield.
        let departed = CAPTAIN
            .replace(
                "white: 2, colorless: 4, red: 1",
                "white: 2, colorless: 5, red: 1, black: 1",
            )
            .replace(
                "  A cast \"Lightning Bolt\"",
                "  A cast \"Fell\" as $remove targeting $captain;\n  A cast \"Lightning Bolt\"",
            );
        facts(
            &departed,
            &[
                "$captain.zone = A.graveyard;",
                "B.life = 17;",
                "$blocker.damage = 0;",
                "$blocked.damage = 0;",
            ],
        );
    }

    pub(crate) fn aspirant_beholds_hand_or_permanent_or_pays_exact_tax() {
        let revealed = ASPIRANT.replace(
            "as $witness { owner = A; controller = A; zone = battlefield;",
            "as $witness { owner = A; zone = hand;",
        );
        facts(
            &revealed,
            &[
                "$witness.zone = A.hand;",
                "$aspirant.power = 2;",
                "$observer.power = 3;",
            ],
        );
        for source in [
            replace_fixture_once(
                ASPIRANT,
                "card \"Goldmeadow Harrier\" as $witness",
                "card \"Grizzly Bears\" as $witness",
            ),
            ASPIRANT.replace(
                "as $witness { owner = A; controller = A;",
                "as $witness { owner = B; controller = B;",
            ),
        ] {
            run(&source, false);
        }
        let tax = replace_fixture_once(
            &actions(ASPIRANT, "A cast $aspirant;").replace(
                "mana A = { white: 1 };",
                "mana A = { white: 1, colorless: 2 };",
            ),
            "card \"Goldmeadow Harrier\" as $witness",
            "card \"Grizzly Bears\" as $witness",
        );
        facts(
            &tax,
            &[
                "$aspirant.zone = battlefield;",
                "$witness.zone = battlefield;",
            ],
        );
        run(&tax.replace("colorless: 2", "colorless: 1"), false);
    }

    pub(crate) fn aspirant_filters_entries_stacks_and_expires() {
        let source = replace_fixture_once(
            ASPIRANT,
            "state {",
            "definitions {\n  card @entry { name = \"Generic Entry\"; types = [creature]; power = 1; toughness = 1; abilities { keyword flash; } }\n  card @artifact { name = \"Generic Artifact Entry\"; types = [artifact]; }\n}\nstate {",
        );
        let entries = "A cast $aspirant choosing { sacrifice = $witness; };\nA cast @artifact as $artifact;\nA pass priority;\nB cast @entry as $opponent;";
        facts(
            &actions(&source, entries),
            &[
                "$observer.power = 3;",
                "$observer.toughness = 2;",
                "$aspirant.power = 2;",
                "$aspirant.toughness = 1;",
            ],
        );
        // Each controlled entry creates two triggers; explicitly order and resolve both.
        let settlement = "A pass priority;\nB pass priority;\nA choose for $observer choice 0 = ordered [1, 2];\nA pass priority;\nB pass priority;\nA pass priority;\nB pass priority;";
        let repeated = format!(
            "{entries}\nA cast @entry as $first hold;\n{settlement}\nA cast @entry as $second hold;\n{settlement}"
        );
        facts(
            &actions(&source, &repeated),
            &[
                "$observer.power = 5;",
                "$observer.toughness = 4;",
                "$aspirant.power = 4;",
                "$aspirant.toughness = 3;",
            ],
        );
        let end = ending(&actions(
            &source,
            "A cast @entry as $entry;\nA pass priority;\nB pass priority;",
        ));
        facts(&end, &["$observer.power = 2;", "$observer.toughness = 1;"]);
    }

    pub(crate) fn token_flying_and_deathtouch_are_functional() {
        // Make the token block a durable flyer on the following turn. A ground
        // token rejects this block; losing deathtouch leaves the 4/4 attacker alive.
        let source = QUEEN
            .replace(
                "as $attacker { owner = A; controller = A;",
                "as $attacker { owner = B; controller = B;",
            )
            .replace(
                "state {",
                "state {\n  card \"Island\" as $draw { owner = B; zone = library; }",
            );
        let mut commands = String::from("A cast $queen;\nA attack [] at B;\n");
        for _ in 0..2 {
            commands.push_str("A pass priority;\nB pass priority;\n");
        }
        commands
            .push_str("B attack [$attacker] at A hold;\nA block [$created_token_1 -> $attacker];");
        facts(
            &actions(&source, &commands),
            &[
                "$attacker.zone = B.graveyard;",
                "$created_token_2.zone = battlefield;",
            ],
        );
        // Demon flying: ground blocks must be refused after a legal entry/haste.
        let source = PRIEST.replace("state {", "definitions {\n  card @haste { name = \"Generic Haste\"; types = [instant]; oracle_text = \"Target creature gains haste until end of turn.\"; }\n  card @ground { name = \"Generic Ground Blocker\"; types = [creature]; power = 0; toughness = 8; }\n}\nstate {\n  card @ground as $ground { owner = B; controller = B; zone = battlefield; }")
        .replace("active = B; phase = postcombat_main;", "active = A; phase = precombat_main;")
        .replace("holder = B; started_with = B;", "holder = A; started_with = A;");
        let commands = "A cast $enters;\nA cast @haste as $haste targeting $created_token_1;\nA attack [$created_token_1] at B hold;";
        facts(
            &actions(&source, &format!("{commands}\nB block [];")),
            &["B.life = 15;"],
        );
        run(
            &actions(
                &source,
                &format!("{commands}\nB block [$ground -> $created_token_1];"),
            ),
            false,
        );
    }

    pub(crate) fn mana_helpers_and_required_attack_obey_restrictions() {
        for source in [
            BREAKER.replace(
                "as $helper2 { owner = A; controller = A; zone = battlefield;",
                "as $helper2 { owner = A; controller = A; zone = battlefield; tapped = true;",
            ),
            BREAKER.replace(
                "as $helper2 { owner = A; controller = A;",
                "as $helper2 { owner = B; controller = B;",
            ),
            replace_fixture_once(
                BREAKER,
                "card \"Urza's Bauble\" as $helper2 { owner = A; controller = A; zone = battlefield; }",
                "card \"Seal of Cleansing\" as $helper2 { owner = A; controller = A; zone = battlefield; }",
            ),
        ] {
            let source = source.replace(
                "as $must_attack { owner = A; controller = A; zone = battlefield;",
                "as $must_attack { owner = A; controller = A; zone = battlefield; tapped = true;",
            );
            run(&actions(&source, "A cast $cast_breaker;"), false);
        }
        run(&actions(BREAKER, "A attack [] at B;"), false);
        let tapped = BREAKER.replace(
            "as $must_attack { owner = A; controller = A; zone = battlefield;",
            "as $must_attack { owner = A; controller = A; zone = battlefield; tapped = true;",
        );
        facts(&actions(&tapped, "A attack [] at B;"), &["B.life = 20;"]);
        let source = MERROW.replace(
            "state {",
            "state {\n  card \"Valiant Guard\" as $ground { owner = B; controller = B; zone = battlefield; }",
        );
        run(
            &actions(
                &source,
                "A cast $skyswimmer;\nA cast \"Unnatural Speed\" as $haste targeting $skyswimmer;\nA attack [$skyswimmer] at B hold;\nB block [$ground -> $skyswimmer];",
            ),
            false,
        );
        for source in [
            MERROW.replace(
                "card \"Merfolk of the Pearl Trident\" as $blue_helper",
                "card \"Raging Goblin\" as $blue_helper",
            ),
            MERROW.replace(
                "as $blue_helper { owner = A; controller = A; zone = battlefield;",
                "as $blue_helper { owner = A; controller = A; zone = battlefield; tapped = true;",
            ),
        ] {
            run(&actions(&source, "A cast $skyswimmer;"), false);
        }
    }

    pub(crate) fn forestcycling_reveals_allows_no_find_and_rejects_other_land() {
        let executed = run(BRISTLEBACK, true);
        for player in executed.fixture.players.values() {
            assert!(executed.fixture.engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
            matches!(&event.kind, vizier_magic::state::MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
                if viewer == player && !grants.is_empty())
        }), "Forest must be revealed to both players");
        }
        let no_find = BRISTLEBACK.replace("choice 0 = $forest", "choice 0 = []");
        facts(
            &no_find,
            &[
                "$forest.zone = A.library;",
                "$cycler.zone = A.graveyard;",
                "A.library.identity_epoch = 1;",
            ],
        );
        run(
            &actions(
                BRISTLEBACK,
                "A activate $cycler ability printed 2;\nA choose for $cycler choice 0 = $nonforest;",
            ),
            false,
        );
        // Only one untapped source is left for the cycling cost.
        let short = BRISTLEBACK
            .lines()
            .filter(|line| !line.contains(" as $a_") || line.contains(" as $a_wastes_1 "))
            .collect::<Vec<_>>()
            .join("\n");
        assert_ne!(short, BRISTLEBACK.trim_end_matches('\n'));
        run(
            &actions(&short, "A activate $cycler ability printed 2;"),
            false,
        );
        run(
            &actions(
                &BRISTLEBACK.replace(
                    "as $cycler { owner = A; zone = hand;",
                    "as $cycler { owner = A; controller = A; zone = battlefield;",
                ),
                "A activate $cycler ability printed 2;",
            ),
            false,
        );
    }

    pub(crate) fn cohort_changeling_applies_in_hand_and_to_tokens() {
        let reveal = actions(
            COHORT_PROBE,
            "A cast $behold_source choosing { sacrifice = $cohort; };",
        );
        facts(
            &reveal,
            &[
                "$cohort.zone = A.hand;",
                "$behold_source.zone = A.graveyard;",
            ],
        );
        for subtype in ["Dragon", "Elf"] {
            facts(
                &COHORT_PROBE.replace("behold a Kithkin", &format!("behold a {subtype}")),
                &[
                    "$cohort.zone = battlefield;",
                    "$created_token_1.zone = battlefield;",
                    "$created_token_1.power = 2;",
                    "$created_token_1.toughness = 2;",
                ],
            );
        }
    }

    pub(crate) fn entry_tokens_have_exact_counts_and_characteristics() {
        for (source, count, colors, subtype, power, toughness) in [
            (CAPTAIN, 2, "[white]", Some("Soldier"), 1, 1),
            (PRIEST, 1, "[black]", Some("Demon"), 5, 5),
            (COHORT, 1, "[]", None, 2, 2),
            (MERROW, 1, "[blue, white]", Some("Merfolk"), 1, 1),
            (BRISTLEBACK, 1, "[green]", Some("Dinosaur"), 3, 3),
            (QUEEN, 4, "[green]", Some("Insect"), 1, 1),
        ] {
            let output = observation(source);
            assert_eq!(
                output
                    .lines()
                    .filter(|line| {
                        line.starts_with("$created_token_")
                            && line.ends_with(".zone = battlefield;")
                    })
                    .count(),
                count,
                "{output}"
            );
            for index in 1..=count {
                let alias = format!("$created_token_{index}");
                let mut expected = vec![
                    format!("{alias}.owner = A;"),
                    format!("{alias}.controller = A;"),
                    format!("{alias}.card_types = [\"Creature\"];"),
                    format!("{alias}.colors = {colors};"),
                    format!("{alias}.power = {power};"),
                    format!("{alias}.toughness = {toughness};"),
                ];
                if let Some(subtype) = subtype {
                    expected.push(format!("{alias}.subtypes = [\"{subtype}\"];"));
                }
                for fact in expected {
                    assert!(
                        output.lines().any(|line| line == fact),
                        "missing {fact}: {output}"
                    );
                }
            }
        }
    }
}

pub(crate) use reviewed::{
    aspirant_beholds_hand_or_permanent_or_pays_exact_tax,
    aspirant_filters_entries_stacks_and_expires,
    captain_requires_own_soldier_and_white_mana_and_shield_expires,
    cohort_changeling_applies_in_hand_and_to_tokens,
    entry_tokens_have_exact_counts_and_characteristics,
    forestcycling_reveals_allows_no_find_and_rejects_other_land,
    mana_helpers_and_required_attack_obey_restrictions, token_flying_and_deathtouch_are_functional,
};
