//! Review proof for the canonical splice and soulshift cards.
//!
//! Recipient impact: existing splice payment/target continuations, source-death
//! triggers, optional moves, tokens and temporary effects are composed unchanged.
//! Owners are `compiler_splice`, `compiler_triggers::soulshift` and the MTG casting,
//! zone-move and continuous-effect evaluators. Positive/negative foundation proof
//! includes `foundation.splice.arcane` / `foundation.splice.non_arcane` and
//! `foundation.effects.soulshift_inclusive` /
//! `foundation.effects.soulshift_rejects_too_large`.
//! Native evidence only: recipient support is unverified pending an exact
//! report from the unified integration checkout.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

const TORII: &str = include_str!("testdata/torii-watchward-probe.mtg");
const LAUGHTER: &str = include_str!("testdata/hideous-laughter-probe.mtg");
const LIFTED: &str = include_str!("testdata/lifted-by-clouds-probe.mtg");
const REVIVAL: &str = include_str!("testdata/soulless-revival-probe.mtg");
const VORTEX: &str = include_str!("testdata/consuming-vortex-probe.mtg");
const WEAR: &str = include_str!("testdata/wear-away-probe.mtg");
const SKILL: &str = include_str!("../../../compliance/cases/sets/MH1/splicer-s-skill.mtg");
const VISIT: &str = include_str!("testdata/sets-SOK-spiritual-visit-mutation.mtg");

fn session(names: &[&str]) -> impl FnMut(&str, CaseCategory) -> String {
    let names = names
        .iter()
        .copied()
        .chain(["Plains", "Island", "Swamp", "Mountain", "Forest"])
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, category| {
        let parsed = parse_input(source, "splice-soulshift-counterexample.mtg").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let mut fixture = build_fixture(&input, pack).unwrap();
        fixture
            .engine
            .set_execution_mode(vizier_magic::ExecutionMode::Checked);
        let executed = execute_fixture(fixture, &input).unwrap();
        assert_eq!(executed.report.category, category, "{:?}", executed.report);
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{:?}",
            executed.report
        );
        let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
        assert!(
            executed.report.outcomes[..preceding]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    vizier_protocol::vizier::test::compliance::v1::ActionResult::Committed
                        | vizier_protocol::vizier::test::compliance::v1::ActionResult::Suspended
                )),
            "{:?}",
            executed.report
        );
        if category == CaseCategory::Illegal {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                vizier_protocol::vizier::test::compliance::v1::ActionResult::Rejected
            );
            assert_ne!(executed.report.diagnostic.as_deref(), Some("no_priority"));
            return String::new();
        }
        assert!(executed.report.replay_checked);
        serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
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

fn before(source: &str, action: &str) -> String {
    format!("{}\n}}\n", source.split_once(action).unwrap().0)
}

fn append(source: &str, actions: &str) -> String {
    format!(
        "{}\n{actions}\n}}\n",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

pub(crate) fn torii_vigilance_and_optional_soulshift_are_observed_before_departure() {
    let mut run = session(&[
        "Torii Watchward",
        "Accursed Spirit",
        "Banshee of the Dread Choir",
        "Go for the Throat",
    ]);
    facts(
        &run(
            &before(TORII, "  A cast \"Go for the Throat\" as $destroy "),
            CaseCategory::Legal,
        ),
        &[
            "$watchward.zone = battlefield;",
            "$watchward.tapped = false;",
            "$vigilant.tapped = false;",
        ],
    );
    let accepted = before(TORII, "  A cast \"Go for the Throat\" as $second_destroy ");
    facts(
        &run(&accepted, CaseCategory::Legal),
        &["$spirit.zone = A.hand;"],
    );
    let declined = accepted.replace(
        "A choose for $watchward choice 0 = $watchward;",
        "A cancel decision;",
    );
    facts(
        &run(&declined, CaseCategory::Legal),
        &["$spirit.zone = A.graveyard;", "stack.objects = [];"],
    );
}

pub(crate) fn torii_soulshift_rejects_ineligible_targets() {
    let mut run = session(&[
        "Torii Watchward",
        "Accursed Spirit",
        "Banshee of the Dread Choir",
        "Go for the Throat",
        "Dwarven Trader",
    ]);
    let selection = before(TORII, "  A pass priority;");
    for scenario in [
        selection.replace("choice 0 = $spirit", "choice 0 = $large"),
        selection.replace("choice 0 = $spirit", "choice 0 = $watchward"),
        selection.replace(
            "as $spirit { owner = A; zone = A.graveyard;",
            "as $spirit { owner = A; zone = A.hand;",
        ),
        selection.replace(
            "as $spirit { owner = A; zone = A.graveyard;",
            "as $spirit { owner = B; zone = B.graveyard;",
        ),
        selection.replace(
            "card \"Accursed Spirit\" as $spirit ",
            "card \"Dwarven Trader\" as $spirit ",
        ),
    ] {
        run(&scenario, CaseCategory::Illegal);
    }
}

pub(crate) fn torii_soulshift_accepts_noncreature_spirits_and_uses_its_controller() {
    let mut run = session(&[
        "Torii Watchward",
        "Accursed Spirit",
        "Banshee of the Dread Choir",
        "Go for the Throat",
    ]);
    let accepted = before(TORII, "  A cast \"Go for the Throat\" as $second_destroy ");
    let kindred = accepted
        .replace(
            "definitions {}",
            r#"definitions {
  card @kindred_spirit { name = "Generic Kindred Spirit"; types = [kindred, sorcery]; subtypes = [spirit]; mana_cost = [generic 4]; }
}"#,
        )
        .replace("card \"Accursed Spirit\" as $spirit ", "card @kindred_spirit as $spirit ");
    facts(
        &run(&kindred, CaseCategory::Legal),
        &["$spirit.zone = A.hand;"],
    );
    let borrowed = accepted.replace(
        "as $watchward { owner = A; controller = A;",
        "as $watchward { owner = B; controller = A;",
    );
    facts(
        &run(&borrowed, CaseCategory::Legal),
        &["$watchward.zone = B.graveyard;", "$spirit.zone = A.hand;"],
    );
}

pub(crate) fn hideous_laughter_modifies_both_sides_stacks_and_expires() {
    let mut run = session(&["Hideous Laughter", "Vital Surge", "Bonebreaker Giant"]);
    facts(
        &run(&before(LAUGHTER, "  A begin_cast"), CaseCategory::Legal),
        &[
            "$survivor.power = 3;",
            "$survivor.toughness = 3;",
            "$opponent_survivor.power = 3;",
            "$opponent_survivor.toughness = 3;",
            "$small_a.zone = A.graveyard;",
            "$small_b.zone = B.graveyard;",
        ],
    );
    let spliced = LAUGHTER
        .rsplit_once("  A pass priority;\n  B pass priority;")
        .unwrap()
        .0;
    facts(
        &run(&format!("{spliced}\n}}\n"), CaseCategory::Legal),
        &[
            "$survivor.power = 1;",
            "$survivor.toughness = 1;",
            "$laughter.zone = A.hand;",
            "A.life = 23;",
            "$opponent_survivor.power = 1;",
            "$opponent_survivor.toughness = 1;",
        ],
    );
    let late = format!("{spliced}\n}}\n").replace("state {", "definitions {\n  card @late { name = \"Generic Late Spirit\"; types = [instant]; oracle_text = \"Create a 5/5 colorless Spirit creature token.\"; }\n}\n\nstate {");
    facts(
        &run(
            &append(&late, "  A cast @late as $late;"),
            CaseCategory::Legal,
        ),
        &[
            "$created_token_1.power = 5;",
            "$created_token_1.toughness = 5;",
            "$survivor.power = 1;",
        ],
    );
    facts(
        &run(LAUGHTER, CaseCategory::Legal),
        &[
            "$survivor.power = 5;",
            "$survivor.toughness = 5;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn spliced_and_ordinary_targets_obey_the_card_filters() {
    let mut run = session(&[
        "Wear Away",
        "Soulless Revival",
        "Consuming Vortex",
        "Dwarven Trader",
        "Urza's Bauble",
        "Balduvian Bears",
    ]);
    for source in [WEAR, REVIVAL, VORTEX] {
        let ordinary = before(source, "  A begin_cast $host;");
        let invalid = if source == WEAR {
            ordinary.replace(
                "card \"Urza's Bauble\" as $artifact",
                "card \"Dwarven Trader\" as $artifact",
            )
        } else if source == REVIVAL {
            ordinary.replace("target_group 1 = [$own]", "target_group 1 = [$opponent]")
        } else {
            ordinary.replace(
                "card \"Balduvian Bears\" as $borrowed",
                "card \"Urza's Bauble\" as $borrowed",
            )
        };
        run(&invalid, CaseCategory::Illegal);
        // Invalid splice targets must be rejected at the issued choice as well.
        let selection = before(source, "  A payment auto;");
        let selection = if source == WEAR {
            selection.replace("state {", "state {\n  card \"Urza's Bauble\" as $spare { owner = B; controller = B; zone = battlefield; }")
        } else if source == VORTEX {
            selection.replace("state {", "state {\n  card \"Balduvian Bears\" as $spare { owner = B; controller = B; zone = battlefield; }")
        } else {
            selection
        };
        let invalid = if source == WEAR {
            selection.replace(
                "card \"Seal of Cleansing\" as $enchantment",
                "card \"Dwarven Trader\" as $enchantment",
            )
        } else if source == REVIVAL {
            selection.replace("choice 0 = $own_spliced", "choice 0 = $opponent")
        } else {
            selection.replace(
                "card \"Balduvian Bears\" as $lent",
                "card \"Urza's Bauble\" as $lent",
            )
        };
        run(&invalid, CaseCategory::Illegal);
    }
}

pub(crate) fn arcane_splice_rejects_non_arcane_hosts_for_each_assigned_card() {
    let mut run = session(&[
        "Hideous Laughter",
        "Lifted by Clouds",
        "Soulless Revival",
        "Consuming Vortex",
        "Wear Away",
        "Spiritual Visit",
        "Fog",
    ]);
    for source in [LAUGHTER, LIFTED, REVIVAL, VORTEX, WEAR, VISIT] {
        let election = source.split_once("  A payment splice ").unwrap();
        let through_election = election.1.split_once(';').unwrap().0;
        let scenario = format!("{}  A payment splice {through_election};\n}}\n", election.0)
            .replace("card \"Vital Surge\" as $host", "card \"Fog\" as $host")
            .replace(
                "A begin_cast $host;",
                "A begin_cast $host;\n  A payment spend green;",
            );
        run(&scenario, CaseCategory::Illegal);
    }
}

pub(crate) fn lifted_by_clouds_ordinary_cast_grants_flying_and_cleanup_removes_it() {
    let mut run = session(&["Lifted by Clouds", "Island"]);
    let ordinary = LIFTED.replace("blue: 1", "blue: 3").replace(
        "  A begin_cast $host;\n  A payment splice $lifted;\n  A choose for $host choice 0 = $target;\n  A payment auto;",
        "  A cast $lifted targeting $target;",
    );
    facts(
        &run(&ordinary, CaseCategory::Legal),
        &[
            "$lifted.zone = A.graveyard;",
            "$target.damage = 1;",
            "$blocker.zone = B.graveyard;",
        ],
    );
    let ending = before(LIFTED, "  A attack").replace("state {", "state {\n  turn { number = 2; active = B; phase = ending; step = end; upcoming = [A, B]; }\n  priority { holder = A; started_with = B; passed = [B]; }\n  card \"Island\" as $draw { owner = A; zone = library; }");
    let ending = ending.replace("state {", "definitions {\n  card @ground { name = \"Generic Ground Damage\"; types = [instant]; abilities { spell deal_damage_each 3 creature without_keyword flying and_players; } }\n}\n\nstate {");
    let protected = append(
        &ending,
        "  B pass priority;\n  A cast @ground as $first_ground;",
    );
    facts(
        &run(&protected, CaseCategory::Legal),
        &["$target.zone = battlefield;", "$target.damage = 0;"],
    );
    let expired = append(
        &protected,
        "  B pass priority;\n  A pass priority;\n  A cast @ground as $second_ground;",
    );
    facts(
        &run(&expired, CaseCategory::Legal),
        &["$target.zone = A.graveyard;"],
    );
}

pub(crate) fn splice_is_optional_and_skill_can_be_cast_after_repeated_splicing() {
    crate::splice_nonmana_tests::sacrifice_splice_executes_and_retains_card_without_changing_unselected_permanents();
    let mut run = session(&[
        "Splicer's Skill",
        "Spiritual Visit",
        "Blessed Wine",
        "Chaplain's Blessing",
    ]);
    let no_splice = before(VISIT, "  A payment splice");
    let no_splice = append(
        &no_splice,
        "  A payment auto;\n  A pass priority;\n  B pass priority;",
    );
    let output = run(&no_splice, CaseCategory::Legal);
    facts(&output, &["$spliced.zone = A.hand;", "A.life = 23;"]);
    assert!(!output.contains("$created_token_2.zone"), "{output}");
    let reused = SKILL.replace("A cast $ordinary;", "A cast $skill;");
    facts(
        &run(&reused, CaseCategory::Legal),
        &[
            "$skill.zone = A.graveyard;",
            "$ordinary.zone = A.hand;",
            "$created_token_3.power = 3;",
            "A.life = 26;",
        ],
    );
}

pub(crate) fn every_assigned_splice_pays_its_exact_cost_in_addition_to_the_host() {
    crate::splice_nonmana_tests::sacrifice_splice_refuses_wrong_subtype_controller_count_and_host();
    let mut run = session(&[
        "Hideous Laughter",
        "Lifted by Clouds",
        "Soulless Revival",
        "Consuming Vortex",
        "Wear Away",
        "Spiritual Visit",
        "Splicer's Skill",
        "Blessed Wine",
        "Chaplain's Blessing",
    ]);
    for (source, host, spliced, target, enough, short) in [
        (
            LAUGHTER,
            "$host",
            "$laughter",
            None,
            "black: 5, green: 1, colorless: 1",
            "black: 4, green: 1, colorless: 1",
        ),
        (
            LIFTED,
            "$host",
            "$lifted",
            Some("$target"),
            "blue: 2, green: 1, colorless: 1",
            "blue: 1, green: 1, colorless: 1",
        ),
        (
            REVIVAL,
            "$host",
            "$spliced",
            Some("$own_spliced"),
            "black: 2, green: 1, colorless: 1",
            "black: 1, green: 1, colorless: 1",
        ),
        (
            VORTEX,
            "$host",
            "$spliced",
            Some("$lent"),
            "blue: 4, green: 1, colorless: 1",
            "blue: 3, green: 1, colorless: 1",
        ),
        (
            WEAR,
            "$host",
            "$spliced",
            Some("$enchantment"),
            "green: 5, colorless: 1",
            "green: 4, colorless: 1",
        ),
        (
            VISIT,
            "$host",
            "$spliced",
            None,
            "white: 1, green: 1, colorless: 1",
            "green: 1, colorless: 1",
        ),
        (SKILL, "$instant", "$skill", None, "white: 6", "white: 5"),
    ] {
        let setup = source.split_once("actions {").unwrap().0;
        let mana = source
            .lines()
            .find(|line| line.trim_start().starts_with("mana A ="))
            .unwrap();
        let choice = target.map_or(String::new(), |target| {
            format!("  A choose for {host} choice 0 = {target};\n")
        });
        let actions = format!(
            "actions {{\n  A begin_cast {host};\n  A payment splice {spliced};\n{choice}  A payment auto;\n}}\n"
        );
        let paid = format!(
            "{}{actions}",
            setup.replace(mana, &format!("  mana A = {{ {enough} }};"))
        );
        let resolved = append(&paid, "  A pass priority;\n  B pass priority;");
        facts(
            &run(&resolved, CaseCategory::Legal),
            &[
                &format!("{host}.zone = A.graveyard;"),
                &format!("{spliced}.zone = A.hand;"),
                if source == SKILL {
                    "A.life = 21;"
                } else {
                    "A.life = 23;"
                },
            ],
        );
        let unpaid = paid.replace(
            &format!("mana A = {{ {enough} }};"),
            &format!("mana A = {{ {short} }};"),
        );
        run(&unpaid, CaseCategory::Illegal);
    }
}
