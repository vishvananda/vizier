//! These Oracle cards compose existing evolve, characteristic-count, counter-mana,
//! combat, ward and Adventure shapes. Owners include `compiler_static_power_toughness`,
//! `compiler_library_search_basic_land`, the triggered keyword compiler and their
//! typed engine evaluators. Positive proof is the eight canonical set cases; negative
//! probes below cover defender, menace, unblockability, mana, ward and basic search.
//! `foundation.mana.zero_output_counter_mana_activation` repairs the shared
//! `game::projection_actions` omission of legal zero-output mana activations.
//! Both recipients execute initialization, trigger resolution, payment, search,
//! exile and recasting boundaries with wire round trips and independent roots.
//! This is local recipient evidence; unified integration admission is unverified.

use crate::{
    CaseCategory, CasePackCompiler, ComplianceErrorKind, ExecutedFixture, ExecutionPath,
    build_fixture, elaborate_input, execute_fixture_with_path, observe, parse_input,
    serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! case {
    ($path:literal, $extension:literal) => {
        include_str!(concat!(
            "../../../compliance/cases/sets/",
            $path,
            $extension
        ))
    };
}

const ANEMONES: &str = case!("GTC/clinging-anemones", ".mtg");
const SAGE: &str = include_str!("testdata/gyre-sage-probe.mtg");
const SLUG: &str = case!("MH1/gluttonous-slug", ".mtg");
const KRASIS: &str = case!("GTC/elusive-krasis", ".mtg");
const GIANT: &str = case!("ELD/beanstalk-giant-fertile-footsteps", ".mtg");
const WARD: &str = case!("EOE/harmonious-grovestrider", ".mtg");
const INCARNATE: &str = case!("ORI/zendikar-incarnate", ".mtg");

fn compiler() -> CasePackCompiler {
    CasePackCompiler::for_named_cards(&[
        "Zendikar Incarnate",
        "Behemoth Sledge",
        "Beanstalk Giant // Fertile Footsteps",
        "Harmonious Grovestrider",
        "Clinging Anemones",
        "Gyre Sage",
        "Gluttonous Slug",
        "Elusive Krasis",
        "Battering Krasis",
        "Lightning Bolt",
        "Giant Growth",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap()
}

fn with_actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn prefix(source: &str, marker: &str) -> String {
    format!("{}}}\n", source.split_once(marker).unwrap().0)
}

fn run(
    compiler: &CasePackCompiler,
    source: &str,
    path: ExecutionPath,
    rejected: bool,
) -> (ExecutedFixture, String) {
    let parsed = parse_input(source, "evolve-land-count-review.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let prefix_result = if rejected && matches!(path, ExecutionPath::PlayerView) {
        let mut prefix_input = input.clone();
        prefix_input.actions.pop();
        let fixture = build_fixture(&input, pack.clone()).unwrap();
        let result = execute_fixture_with_path(fixture, &prefix_input, path).unwrap();
        assert_eq!(
            result.report.category,
            CaseCategory::Legal,
            "{:?}",
            result.report
        );
        assert_eq!(result.report.outcomes.len(), prefix_input.actions.len());
        assert!(result.report.replay_checked);
        Some(result)
    } else {
        None
    };
    let fixture = build_fixture(&input, pack).unwrap();
    let result = match execute_fixture_with_path(fixture, &input, path) {
        Ok(result) => {
            assert_eq!(
                result.report.outcomes.len(),
                input.actions.len(),
                "{:?}",
                result.report
            );
            assert_eq!(
                result.report.category,
                if rejected {
                    CaseCategory::Illegal
                } else {
                    CaseCategory::Legal
                },
                "{:?}\n{source}",
                result.report
            );
            let successful = input.actions.len() - usize::from(rejected);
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
            if rejected {
                assert_eq!(
                    result.report.outcomes.last().unwrap().result(),
                    proto::ActionResult::Rejected
                );
            } else {
                assert!(result.report.replay_checked);
            }
            result
        }
        Err(error) => {
            assert_eq!(
                error.kind(),
                ComplianceErrorKind::RecipientRejected,
                "{error}\n{source}"
            );
            prefix_result.unwrap_or_else(|| {
                panic!("only the final recipient action may be refused: {error}\n{source}")
            })
        }
    };
    let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
    (result, output)
}

fn facts(output: &str, expected: &str) {
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}

fn compare(compiler: &CasePackCompiler, source: &str, check: &str) -> ExecutedFixture {
    let (result, native) = run(compiler, source, ExecutionPath::Native, false);
    facts(&native, check);
    let (_, recipient) = run(compiler, source, ExecutionPath::PlayerView, false);
    assert_eq!(native, recipient);
    result
}

pub(crate) fn evolve_compositions_agree_through_views() {
    let compiler = compiler();
    for (source, check) in [
        (ANEMONES, case!("GTC/clinging-anemones", ".check")),
        (SAGE, include_str!("testdata/gyre-sage-probe.check")),
        (SLUG, case!("MH1/gluttonous-slug", ".check")),
        (KRASIS, case!("GTC/elusive-krasis", ".check")),
        (
            case!("DGM/battering-krasis", ".mtg"),
            case!("DGM/battering-krasis", ".check"),
        ),
    ] {
        compare(&compiler, source, check);
    }
}

pub(crate) fn land_count_and_adventure_sequences_agree_through_views() {
    let compiler = compiler();
    for (source, check) in [
        (INCARNATE, case!("ORI/zendikar-incarnate", ".check")),
        (WARD, case!("EOE/harmonious-grovestrider", ".check")),
    ] {
        compare(&compiler, source, check);
    }
    let giant = compare(
        &compiler,
        GIANT,
        case!("ELD/beanstalk-giant-fertile-footsteps", ".check"),
    );
    assert_eq!(
        giant
            .fixture
            .engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter(|event| matches!(
                event.kind,
                vizier_magic::state::MagicEventKind::RegionShuffled(_)
            ))
            .count(),
        2
    );
    compare(
        &compiler,
        &with_actions(INCARNATE, "A pass priority;"),
        "$incarnate.power = 3;\n$incarnate.toughness = 4;",
    );
}

#[test]
fn zendikar_incarnate_ignores_archived_nonland_forest_subtype() {
    let compiler = compiler();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/zendikar-incarnate-nonland-forest-subtype-original.mtg"),
        include_str!("testdata/zendikar-incarnate-nonland-forest-subtype-original.check"),
    );
}

pub(crate) fn evolved_creatures_reject_only_the_forbidden_combat_action() {
    let compiler = compiler();
    let anemones = format!(
        "{}  A attack [$anemones] at B hold;\n}}\n",
        ANEMONES.rsplit_once('}').unwrap().0
    );
    let slug = format!(
        "{}  B block [$blocker -> $slug];\n}}\n",
        SLUG.split_once("  B block").unwrap().0
    );
    let krasis = KRASIS.replace("B block [];", "B block [$blocker -> $krasis];");
    for (source, expected) in [
        (anemones, "$anemones.counter[\"+1/+1\"] = 2;"),
        (slug, "$slug.counter[\"+1/+1\"] = 1;"),
        (krasis, "$krasis.counter[\"+1/+1\"] = 1;"),
    ] {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let (result, output) = run(&compiler, &source, path, true);
            assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
            facts(&output, expected);
        }
    }
}

pub(crate) fn counter_mana_zero_exhaustion_and_tap_cost() {
    let compiler = compiler();
    compare(
        &compiler,
        include_str!(
            "../../../compliance/cases/foundation/04-mana/zero-output-counter-mana-activation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/04-mana/zero-output-counter-mana-activation.check"
        ),
    );
    let zero = with_actions(SAGE, "A activate $sage ability printed 2;");
    compare(
        &compiler,
        &zero,
        "$sage.tapped = true;\n$sage.power = 1;\n$sage.toughness = 2;",
    );
    // The standalone printed case includes spare green mana. These refusal
    // probes must pay Growth only from the Sage's actual output.
    let printed_pool = "mana A = { white: 1, blue: 1, green: 2 };";
    assert!(SAGE.contains(printed_pool), "printed Sage mana anchor");
    let no_spare_green = SAGE.replace(printed_pool, "mana A = { white: 1, blue: 1 };");
    let empty = with_actions(
        &no_spare_green,
        "A activate $sage ability printed 2;\nA cast $growth_one targeting $target_one;",
    );
    let again = format!(
        "{}  A activate $sage ability printed 2;\n}}\n",
        no_spare_green.rsplit_once('}').unwrap().0
    );
    let extra = no_spare_green.replace(
        "\n}\n\nactions {",
        "\n  card \"Giant Growth\" as $third { owner = A; zone = A.hand; }\n}\n\nactions {",
    );
    let extra = format!(
        "{}  A cast $third targeting $target_one;\n}}\n",
        extra.rsplit_once('}').unwrap().0
    );
    for source in [empty, again, extra] {
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            run(&compiler, &source, path, true);
        }
    }
}

pub(crate) fn adventure_search_restrictions_and_exile_permission() {
    let compiler = compiler();
    let found = prefix(GIANT, "  A cast $declined");
    for alias in ["nonbasic", "nonland"] {
        let wrong = found.replace("[$searched_land]", &format!("[${alias}]"));
        let parsed = parse_input(&wrong, "invalid-search.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = elaborate_input(parsed, &pack).unwrap();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let fixture = build_fixture(&input, pack.clone()).unwrap();
            let result = execute_fixture_with_path(fixture, &input, path).unwrap();
            assert_eq!(result.report.category, CaseCategory::Illegal);
            assert_eq!(
                result.report.diagnostic.as_deref(),
                Some("object-group answer is outside the pending choice")
            );
        }
    }
    let repeat = format!(
        "{}  A cast $adventure choosing {{ mode_group 1 = [mode 2]; }};\n}}\n",
        found.rsplit_once('}').unwrap().0
    );
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        run(&compiler, &repeat, path, true);
    }
    compare(
        &compiler,
        &with_actions(
            GIANT,
            "A cast $adventure choosing { mode_group 1 = [mode 1]; };",
        ),
        "$adventure.zone = battlefield;\n$adventure.power = 1;\n$adventure.toughness = 1;\n$searched_land.zone = A.library;",
    );
}

pub(crate) fn ward_own_spell_and_exact_payment() {
    let compiler = compiler();
    let own = WARD.replace("  mana B =", "  mana A = { green: 1 };\n  mana B =");
    let own = with_actions(
        &own,
        "B pass priority;\nA cast \"Giant Growth\" as $own_growth targeting $grovestrider;",
    );
    compare(
        &compiler,
        &own,
        "$grovestrider.power = 5;\n$grovestrider.toughness = 5;\n$own_growth.zone = A.graveyard;\nstack.objects = [];",
    );
    let paid = prefix(WARD, "  B pass priority;");
    let short = paid.replace("colorless: 2", "colorless: 1").replace(
        "as $opponent_land { owner = B; controller = B; zone = battlefield; }",
        "as $opponent_land { owner = B; controller = B; zone = battlefield; tapped = true; }",
    );
    run(&compiler, &short, ExecutionPath::Native, true);
    let parsed = parse_input(&short, "ward-insufficient-payment.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let error = execute_fixture_with_path(fixture, &input, ExecutionPath::PlayerView)
        .err()
        .unwrap();
    assert_eq!(error.kind(), ComplianceErrorKind::RecipientRejected);
    let ability = WARD.replace("\nstate {", "\ndefinitions {\n  card @pinger { name = \"Generic Opposing Ward Ability\"; types = [creature]; power = 1; toughness = 1; oracle_text = \"{T}: This creature deals 2 damage to any target.\"; }\n}\n\nstate {")
        .replace("\n}\n\nactions {", "\n  card @pinger as $pinger { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }\n}\n\nactions {");
    compare(
        &compiler,
        &with_actions(
            &ability,
            "B activate $pinger ability printed 1 targeting $grovestrider;\nB payment cancel;",
        ),
        "$grovestrider.zone = battlefield;\n$grovestrider.damage = 0;\n$pinger.tapped = true;\nstack.objects = [];",
    );
}

#[test]
fn repeated_unprinted_evolve_abilities_recheck_independently_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "evolve-repeated-recheck",
            include_bytes!("testdata/evolve-multiple-instances-recheck-original.mtg"),
            include_str!("testdata/evolve-multiple-instances-recheck-original.check"),
        ),
        (
            "evolve-repeated-two-counters",
            include_bytes!("testdata/evolve-multiple-instances-two-counters-original.mtg"),
            include_str!("testdata/evolve-multiple-instances-two-counters-original.check"),
        ),
    ]);
}
