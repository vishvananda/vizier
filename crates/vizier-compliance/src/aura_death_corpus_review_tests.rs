//! Recipient impact: these cards compose existing attached characteristics,
//! `StaticGrantAbility`, upkeep sacrifice, self-pump and attached death capture.
//! Owners: `compiler_granted_ability_attached`, `activation_grant_origin`,
//! `trigger_reference`, `attached_source_return` and `attached_land_animation`.
//! The canonical cases and negative target/combat/payment/choice/departure probes
//! below execute natively and through serialized `PlayerView` action/payment handles.
//! They cover initial views, decisions, zone changes, resolution and cleanup.
//! Positive IDs: `foundation.turn.granted_upkeep_sacrifice_controller`,
//! `foundation.effects.granted_pump_repeat_expires` and the eight set IDs below.
//! Negative foundation IDs: `foundation.effects.enchant_creature_you_control_rejects_opponent`,
//! `foundation.combat.defender_rejects_attacker`,
//! `foundation.effects.attached_source_return_exiled`.
//! Separate unified integration admission and independent-root certification
//! remain unverified here; this packet changes no recipient representation.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/sets/", $path, ".check")),
        )
    };
}
const ANGEL: (&str, &str) = case!("M12/angelic-destiny");
const TALL: (&str, &str) = case!("ELD/tall-as-a-beanstalk");
const END: (&str, &str) = case!("THB/inevitable-end");
const SHADE: (&str, &str) = case!("TOR/shade-s-form");
const FALSE: (&str, &str) = case!("ALL/false-demise");
const PACT: (&str, &str) = case!("AVR/unhallowed-pact");
const APPETITE: (&str, &str) = case!("ROE/demonic-appetite");
const ZENDIKON: (&str, &str) = case!("WWK/guardian-zendikon");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Angelic Destiny",
            "Tall as a Beanstalk",
            "Inevitable End",
            "Shade's Form",
            "False Demise",
            "Unhallowed Pact",
            "Demonic Appetite",
            "Guardian Zendikon",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &str) {
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        if let Some((key, list)) = fact.split_once(" = [") {
            let actual = output
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{key} = [")))
                .unwrap_or_else(|| panic!("missing {fact}\n{output}"));
            let values = |value: &str| {
                value
                    .trim_end_matches("];")
                    .split(',')
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(values(actual), values(list), "{fact}\n{output}");
        } else {
            assert!(
                output.lines().any(|line| line == fact),
                "missing {fact}\n{output}"
            );
        }
    }
}

fn run(source: &str, legal: bool, expected: &str) {
    let parsed = parse_input(source, "aura-corpus-review.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let mut outputs = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = match execute_fixture_with_path(
            build_fixture(&input, pack.clone()).unwrap(),
            &input,
            path,
        ) {
            Ok(result) => result,
            Err(error)
                if !legal
                    && path == ExecutionPath::PlayerView
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                // A recipient may refuse an illegal action before the native
                // diagnostic. Prove its entire setup succeeded on that path;
                // unsupported vocabulary or missing knowledge never qualifies.
                if source.contains("choice 0 = [];") {
                    // A mandatory object choice cannot be observed without a
                    // following choice in this fixture language. Exercise the
                    // identical prefix with a legal selection instead.
                    run(
                        &source.replace("choice 0 = [];", "choice 0 = $host;"),
                        true,
                        "",
                    );
                    continue;
                }
                let mut prefix = input.clone();
                prefix.actions.pop().unwrap();
                let result = execute_fixture_with_path(
                    build_fixture(&prefix, pack.clone()).unwrap(),
                    &prefix,
                    path,
                )
                .unwrap();
                assert_eq!(result.report.category, CaseCategory::Legal);
                assert_eq!(result.report.outcomes.len(), prefix.actions.len());
                assert!(result.report.outcomes.iter().all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )));
                continue;
            }
            Err(error) => panic!("{path:?}: {error:?}\n{source}"),
        };
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            result.report
        );
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {:?}",
            result.report
        );
        let successful = input.actions.len() - usize::from(!legal);
        assert!(
            result.report.outcomes[..successful]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "{path:?}: {:?}",
            result.report
        );
        if legal {
            assert!(result.report.replay_checked);
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            facts(&output, expected);
            outputs.push(output);
        } else {
            assert_eq!(
                result.report.outcomes.last().unwrap().result(),
                ActionResult::Rejected
            );
            assert!(
                !matches!(
                    result.report.diagnostic.as_deref(),
                    Some("no_priority" | "priority_unavailable" | "decision_pending")
                ),
                "{:?}",
                result.report
            );
        }
    }
    if legal {
        assert_eq!(outputs[0], outputs[1]);
    }
}

macro_rules! canonical {
    ($test:ident, $case:ident) => {
        pub(crate) fn $test() {
            run($case.0, true, $case.1);
        }
    };
}
canonical!(angelic_destiny_combat_and_return, ANGEL);
canonical!(tall_as_a_beanstalk_reach_and_types, TALL);
canonical!(inevitable_end_creature_controller_upkeep, END);
canonical!(shades_form_repeat_and_cleanup, SHADE);
canonical!(false_demise_opponents_creature_return, FALSE);
canonical!(unhallowed_pact_opponents_creature_return, PACT);
canonical!(demonic_appetite_upkeep_and_pump, APPETITE);
canonical!(guardian_zendikon_animation_and_return, ZENDIKON);

#[test]
fn creature_auras_reject_noncreatures_and_appetite_rejects_opponent() {
    for (source, alias) in [
        (ANGEL.0, "$static_aura"),
        (TALL.0, "$aura"),
        (END.0, "$aura"),
        (SHADE.0, "$boosting_aura"),
        (FALSE.0, "$aura"),
        (PACT.0, "$aura"),
        (APPETITE.0, "$aura"),
    ] {
        let source = source.replace("state {", "state {\n card \"Forest\" as $invalid { owner = A; controller = A; zone = battlefield; }");
        run(
            &actions(&source, &format!("A cast {alias} targeting $invalid;")),
            false,
            "",
        );
    }
    let own = "as $host { owner = A; controller = A;";
    assert!(APPETITE.0.contains(own));
    let opponent = APPETITE
        .0
        .replace(own, "as $host { owner = B; controller = B;");
    run(
        &actions(&opponent, "A cast $aura targeting $host;"),
        false,
        "",
    );
}

#[test]
fn angelic_flying_rejects_ground_blocker_and_zendikon_defender_rejects_attack() {
    let flyer = "card \"Scion of Ugin\" as $blocker";
    assert!(ANGEL.0.contains(flyer));
    let grounded = ANGEL
        .0
        .replace(flyer, "card \"Balduvian Bears\" as $blocker");
    run(
        &actions(
            &grounded,
            "A cast $static_aura targeting $static_host; A attack [$static_host] at B hold; B block [$blocker -> $static_host];",
        ),
        false,
        "",
    );
    let ready = ZENDIKON.0.replace(
        "zone = battlefield;",
        "zone = battlefield; controlled_since = before_current_turn;",
    );
    run(
        &actions(
            &ready,
            "A cast $static_aura targeting $static_land; A attack [$static_land] at B hold;",
        ),
        false,
        "",
    );
    let forest = "card \"Forest\" as $static_land";
    assert!(ZENDIKON.0.contains(forest));
    let nonland = ZENDIKON
        .0
        .replace(forest, "card \"Balduvian Bears\" as $static_land");
    run(
        &actions(&nonland, "A cast $static_aura targeting $static_land;"),
        false,
        "",
    );
}

pub(crate) fn granted_upkeep_requires_creature_controller_choice() {
    run(
        &END.0.replace("B choose for $host", "A choose for $host"),
        false,
        "",
    );
}

pub(crate) fn granted_upkeep_cannot_be_declined() {
    run(
        &END.0.replace("choice 0 = $sacrifice;", "choice 0 = [];"),
        false,
        "",
    );
}

#[test]
fn granted_upkeep_cannot_sacrifice_opponents_creature() {
    let own = "as $sacrifice { owner = B; controller = B;";
    assert!(END.0.contains(own));
    let foreign = END
        .0
        .replace(own, "as $sacrifice { owner = A; controller = A;");
    run(&foreign, false, "");
}

pub(crate) fn granted_upkeep_allows_sacrificing_enchanted_creature() {
    let source = END.0.replace("choice 0 = $sacrifice;", "choice 0 = $host;");
    run(
        &source,
        true,
        "$host.zone = B.graveyard;\n$aura.zone = A.graveyard;\n$sacrifice.zone = battlefield;",
    );
}

#[test]
fn granted_pump_requires_black_and_belongs_to_creature_controller() {
    let source = actions(
        SHADE.0,
        "A cast $boosting_aura targeting $boosted_host; A activate $boosted_host ability printed 1;",
    );
    let payment = "black: 8, colorless: 4";
    assert!(source.contains(payment));
    run(
        &source.replace(payment, "black: 2, colorless: 10"),
        false,
        "",
    );
    let own = "as $boosted_host { owner = A; controller = A;";
    assert!(source.contains(own));
    let opposing_host = source.replace(own, "as $boosted_host { owner = B; controller = B;");
    run(&opposing_host, false, "");
    let source = opposing_host
        .replace(
            "A activate $boosted_host ability printed 1;",
            "A pass priority; B activate $boosted_host ability printed 1;",
        )
        .replace("mana A =", "mana B = { black: 1 };\n  mana A =");
    run(
        &source,
        true,
        "$boosted_host.power = 3;\n$boosted_host.toughness = 3;",
    );
}

#[test]
fn nondeath_exile_does_not_return_aura_or_host() {
    for (source, removal, exile, mana, body, expected) in [
        (
            ANGEL.0,
            "Bilbo's Deadly Slice",
            "Wander Off",
            "white: 2, colorless: 5, black: 1",
            "A cast $returning_aura targeting $dying_host; A cast $destroy targeting $dying_host;",
            "$dying_host.zone = exile;\n$returning_aura.zone = A.graveyard;",
        ),
        (
            SHADE.0,
            "Bilbo's Deadly Slice",
            "Wander Off",
            "black: 3, colorless: 5",
            "A cast $returning_aura targeting $returning_host; A cast $destroy targeting $returning_host;",
            "$returning_host.zone = exile;\n$returning_aura.zone = A.graveyard;",
        ),
        (
            FALSE.0,
            "Bilbo's Deadly Slice",
            "Wander Off",
            "blue: 1, black: 1, colorless: 5",
            "A cast $aura targeting $host; A cast $destroy targeting $host;",
            "$host.zone = exile;\n$aura.zone = A.graveyard;",
        ),
        (
            PACT.0,
            "Bilbo's Deadly Slice",
            "Wander Off",
            "black: 2, colorless: 5",
            "A cast $aura targeting $host; A cast $destroy targeting $host;",
            "$host.zone = exile;\n$aura.zone = A.graveyard;",
        ),
        (
            ZENDIKON.0,
            "Volcanic Upheaval",
            "Caustic Rain",
            "white: 1, black: 2, colorless: 4",
            "A cast $returning_aura targeting $dying_land; A cast $destroy targeting $dying_land;",
            "$dying_land.zone = exile;\n$returning_aura.zone = A.graveyard;",
        ),
    ] {
        let removal = format!("card \"{removal}\" as $destroy");
        assert!(source.contains(&removal));
        let source = source.replace(&removal, &format!("card \"{exile}\" as $destroy"));
        // Both casts are in the first step, so a declared pool pays them.
        let pool = format!("mana A = {{ {mana} }};");
        let source = if let Some((prefix, payment)) = source.split_once("mana A =") {
            let (_, suffix) = payment.split_once(';').unwrap();
            format!("{prefix}{pool}{suffix}")
        } else {
            // The case pays from lands. Automatic payment could choose other
            // lands for Wander Off on each boundary, so declare the pool.
            let kept = source
                .lines()
                .filter(|line| !line.contains(" as $a_"))
                .collect::<Vec<_>>()
                .join("\n");
            assert_ne!(kept, source.trim_end_matches('\n'));
            kept.replacen("state {", &format!("state {{\n  {pool}"), 1)
        };
        run(&actions(&source, body), true, expected);
    }
}
