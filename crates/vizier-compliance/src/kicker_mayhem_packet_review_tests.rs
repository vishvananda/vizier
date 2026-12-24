//! These cards compose existing kicked-entry, combat, regeneration, temporary
//! modifier and Mayhem owners; they introduce no representation or continuation.
//! Positive proof: the eight assigned set cases. Negative proof: the tests below
//! and foundation.kicked-entry.{counters,reentry}, foundation.casting.mayhem_*.
//! Both command paths are checked at initial, payment, resolution and zone-change
//! boundaries. Recipient admission on the integration checkout remains unverified.

use crate::{CaseCategory, CasePackCompiler, ExecutionPath};
use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const KAVU: &str = include_str!("../../../compliance/cases/sets/INV/kavu-aggressor.mtg");
const SPIDER: &str = include_str!("../../../compliance/cases/sets/INV/pincer-spider.mtg");
const SKELETON: &str = include_str!("../../../compliance/cases/sets/INV/urborg-skeleton.mtg");
const ELITE: &str = include_str!("../../../compliance/cases/sets/INV/llanowar-elite.mtg");
const UNTAMED: &str = include_str!("../../../compliance/cases/sets/DOM/untamed-kavu.mtg");
const SOLDIER: &str = include_str!("../../../compliance/cases/sets/INV/ardent-soldier.mtg");
const SLASH: &str = include_str!("../../../compliance/cases/sets/MSC/sadistic-slash.mtg");
const BOLT: &str = include_str!("../../../compliance/cases/sets/SPM/electro-s-bolt.mtg");

fn with_actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn append_actions(source: &str, actions: &str) -> String {
    format!(
        "{} {actions} }}",
        source.trim_end().strip_suffix('}').unwrap()
    )
}

fn verify(cases: &[(String, Option<&str>, &[&str])]) {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Kavu Aggressor",
        "Pincer Spider",
        "Urborg Skeleton",
        "Llanowar Elite",
        "Untamed Kavu",
        "Ardent Soldier",
        "Sadistic Slash",
        "Electro's Bolt",
        "Tireless Tribe",
        "Cowl Prowler",
        "Colossapede",
        "Great-Horn Krushok",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    for (source, diagnostic, facts) in cases {
        let parsed = crate::parse_input(source, "packet-review.mtg").unwrap();
        let pack = compiler.compile_fixture(&parsed).unwrap();
        let input = crate::elaborate_input(parsed, &pack).unwrap();
        let mut native = None;
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            if path == ExecutionPath::PlayerView && diagnostic.is_some() && input.actions.len() > 1
            {
                let mut prefix = input.clone();
                prefix.actions.pop();
                let fixture = crate::build_fixture(&prefix, pack.clone()).unwrap();
                let result = crate::execute_fixture_with_path(fixture, &prefix, path).unwrap();
                assert_eq!(result.report.category, CaseCategory::Legal);
                assert_eq!(result.report.outcomes.len(), prefix.actions.len());
            }
            let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
            let result = match crate::execute_fixture_with_path(fixture, &input, path) {
                Ok(result) => result,
                Err(error) if path == ExecutionPath::PlayerView && diagnostic.is_some() => {
                    assert_eq!(
                        error.kind(),
                        crate::ComplianceErrorKind::RecipientRejected,
                        "{error}"
                    );
                    continue;
                }
                Err(error) => panic!("{path:?}: {error}\n{source}"),
            };
            let observation =
                crate::serialize_observation(&crate::observe(&result, &input).unwrap()).unwrap();
            let report = &result.report;
            assert_eq!(
                report.outcomes.len(),
                input.actions.len(),
                "{path:?}: {report:?}\n{source}"
            );
            let successful = if let Some(expected) = diagnostic {
                assert_eq!(
                    report.category,
                    CaseCategory::Illegal,
                    "{path:?}: {report:?}\n{source}"
                );
                if path == ExecutionPath::Native {
                    assert_eq!(
                        report.diagnostic.as_deref(),
                        Some(*expected),
                        "{report:?}\n{source}"
                    );
                }
                assert_eq!(
                    report.outcomes.last().unwrap().result(),
                    ActionResult::Rejected
                );
                &report.outcomes[..report.outcomes.len() - 1]
            } else {
                assert_eq!(
                    report.category,
                    CaseCategory::Legal,
                    "{path:?}: {report:?}\n{source}"
                );
                assert!(report.replay_checked);
                &report.outcomes[..]
            };
            assert!(
                successful.iter().all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
                "{path:?}: {report:?}"
            );
            for fact in *facts {
                if let Some(key) = fact.strip_suffix(" = absent;") {
                    assert!(!observation.contains(&format!("{key} =")), "{observation}");
                } else {
                    assert!(
                        observation.lines().any(|line| line == *fact),
                        "{path:?}: missing {fact}\n{observation}"
                    );
                }
            }
            if path == ExecutionPath::Native {
                native = Some(observation);
            } else if diagnostic.is_none() {
                assert_eq!(Some(observation), native, "recipient observations differ");
            }
        }
    }
}

pub(crate) fn canonical_cards_agree_at_recipient_boundaries() {
    verify(&[
        (
            KAVU.replace("  A block [$blocker -> $attacker];", ""),
            None,
            &[
                "$kavu.counter[\"+1/+1\"] = 1;",
                "$plain.counter[\"+1/+1\"] = absent;",
            ],
        ),
        (SPIDER.into(), None, &["$entrant.counter[\"+1/+1\"] = 1;"]),
        (
            SKELETON.into(),
            None,
            &[
                "$skeleton.tapped = true;",
                "$skeleton.counter[\"+1/+1\"] = 1;",
            ],
        ),
        (
            ELITE.into(),
            None,
            &["$entrant.counter[\"+1/+1\"] = 5;", "B.life = 16;"],
        ),
        (
            UNTAMED.into(),
            None,
            &[
                "$entrant.counter[\"+1/+1\"] = 3;",
                "$attacker.tapped = false;",
                "B.life = 17;",
            ],
        ),
        (
            SOLDIER.into(),
            None,
            &[
                "$entrant.counter[\"+1/+1\"] = 1;",
                "$attacker.tapped = false;",
            ],
        ),
        (
            SLASH.into(),
            None,
            &[
                "$target.power = 1;",
                "$target.toughness = 1;",
                "$victim.zone = B.graveyard;",
            ],
        ),
        (
            BOLT.into(),
            None,
            &["$target.damage = 4;", "$ordinary_target.damage = 4;"],
        ),
    ]);
}

pub(crate) fn kavu_block_is_rejected_after_both_casts_and_attack_succeed() {
    verify(&[(
        KAVU.into(),
        Some("illegal_blocker"),
        &[
            "$kavu.zone = battlefield;",
            "$kavu.power = 4;",
            "$plain.power = 3;",
        ],
    )]);
}

/// Keep four of the nine Swamps. The empty declared pool keeps default
/// completion from paying the cast.
fn four_swamps(source: &str) -> String {
    let mut short = source.to_owned();
    for index in 5..=9 {
        let line = format!(
            "card \"Swamp\" as $a_swamp_{index} {{ owner = A; controller = A; zone = battlefield; }}"
        );
        assert!(short.contains(&line));
        short = short.replace(&line, "");
    }
    short.replacen("state {", "state {\n  mana A = { black: 0 };", 1)
}

pub(crate) fn kicker_is_additional_and_cannot_be_paid_with_one_less_mana() {
    let cases = [
        (KAVU, "colorless: 8", "colorless: 7", "B", "A", "kavu"),
        (SPIDER, "colorless: 7", "colorless: 6", "B", "A", "entrant"),
        // An empty pair marks the case that pays from lands.
        (SKELETON, "", "", "A", "B", "skeleton"),
        (ELITE, "colorless: 8", "colorless: 7", "A", "B", "entrant"),
        (UNTAMED, "colorless: 5", "colorless: 4", "A", "B", "entrant"),
        (SOLDIER, "colorless: 4", "colorless: 3", "A", "B", "entrant"),
    ]
    .map(|(source, from, to, caster, opponent, alias)| {
        let short = if from.is_empty() {
            four_swamps(source)
        } else {
            assert!(source.contains(from));
            source.replace(from, to)
        };
        (
            with_actions(
                &short,
                &format!(
                    "{caster} cast $plain hold choosing {{ choice 0 = false; }};
             {caster} pass priority; {opponent} pass priority;
             {caster} cast ${alias} choosing {{ choice 0 = true; }};"
                ),
            ),
            Some("cannot_pay"),
            &[
                "$plain.zone = battlefield;",
                "$plain.counter[\"+1/+1\"] = absent;",
            ][..],
        )
    });
    verify(&cases);
}

pub(crate) fn regeneration_consumes_one_shield_per_destruction() {
    let skeleton = SKELETON.replace("black: 5", "black: 8");
    let destruction = "A cast \"Murder\" as $first targeting $skeleton;";
    let second = "A cast \"Murder\" as $second targeting $skeleton;";
    let prefix =
        "A cast $skeleton choosing { choice 0 = false; }; A activate $skeleton ability printed 2;";
    let extra = "A activate $skeleton ability printed 2;";
    verify(&[
        (
            with_actions(&skeleton, &format!("{prefix} {destruction} {second}")),
            None,
            &["$skeleton.zone = A.graveyard;", "stack.objects = [];"],
        ),
        (
            with_actions(
                &skeleton,
                &format!("{prefix} {destruction} {extra} {second}"),
            ),
            None,
            &[
                "$skeleton.zone = battlefield;",
                "$skeleton.tapped = true;",
                "$skeleton.damage = 0;",
            ],
        ),
        (
            with_actions(
                &skeleton,
                &format!(
                    "{prefix} {extra} {destruction} A choose for $skeleton choice 0 = 1; {second}"
                ),
            ),
            None,
            &[
                "$skeleton.zone = battlefield;",
                "$skeleton.tapped = true;",
                "$skeleton.damage = 0;",
            ],
        ),
    ]);
}

#[test]
fn costless_mayhem_requires_payment_of_the_ordinary_cost() {
    let paid = include_str!("testdata/mayhem-ordinary-cost.mtg");
    let unpaid = include_str!("testdata/mayhem-ordinary-cost-unpaid.mtg");
    let paid_facts: Vec<_> = include_str!("testdata/mayhem-ordinary-cost.check")
        .lines()
        .skip(1)
        .collect();
    let unpaid_facts: Vec<_> = include_str!("testdata/mayhem-ordinary-cost-unpaid.check")
        .lines()
        .skip(1)
        .collect();
    verify(&[
        (paid.to_owned(), None, &paid_facts),
        (unpaid.to_owned(), Some("cannot_pay"), &unpaid_facts),
    ]);
}

#[test]
fn mayhem_requires_discard_and_does_not_survive_a_new_incarnation() {
    for (source, alias, color, pool) in [
        (SLASH, "slash", "black", "black: 2, colorless: 4"),
        (BOLT, "bolt", "red", "red: 2, colorless: 3"),
    ] {
        let cast = format!("A cast ${alias} targeting $target;");
        let graveyard = source.replace(
            &format!("as ${alias} {{ owner = A; controller = A; zone = hand; }}"),
            &format!("as ${alias} {{ owner = A; controller = A; zone = graveyard; }}"),
        );
        let small_pool = source.replace(pool, &format!("{color}: 1, colorless: 1"));
        let ample_pool = source.replace(pool, &format!("{color}: 3, colorless: 8"));
        let underpaid = source.replace(pool, &format!("{color}: 1, colorless: 0"));
        let discard_then_cast = format!(
            "A activate $device ability printed 1 choosing {{ discard = ${alias}; }}; {cast}"
        );
        verify(&[
            (with_actions(&graveyard, &cast), Some("not_in_hand"), &[]),
            (with_actions(&small_pool, &cast), Some("cannot_pay"), &[]),
            (
                with_actions(&underpaid, &discard_then_cast),
                Some("cannot_pay"),
                &[],
            ),
            (append_actions(&ample_pool, &cast), Some("not_in_hand"), &[]),
        ]);
    }
}

#[test]
fn mayhem_preserves_instant_and_sorcery_timing() {
    let instant = with_actions(
        SLASH,
        "A activate $device ability printed 1 hold choosing { discard = $slash; };
         A cast $slash targeting $target;",
    );
    let sorcery = with_actions(
        BOLT,
        "A activate $device ability printed 1 hold choosing { discard = $bolt; };
         A cast $bolt targeting $target;",
    );
    let opponent_setup = "state {\n  turn { number = 2; active = B; phase = precombat_main; step = none; upcoming = [A, B]; }\n  priority { holder = A; started_with = A; passed = []; }";
    let opponent_instant = with_actions(
        &SLASH.replace("state {", opponent_setup),
        "A activate $device ability printed 1 choosing { discard = $slash; }; B pass priority;
         A cast $slash targeting $target;",
    );
    let opponent_sorcery = with_actions(
        &BOLT.replace("state {", opponent_setup),
        "A activate $device ability printed 1 choosing { discard = $bolt; }; B pass priority;
         A cast $bolt targeting $target;",
    );
    verify(&[
        (
            opponent_instant,
            None,
            &["$target.power = 1;", "$slash.zone = A.graveyard;"],
        ),
        (
            opponent_sorcery,
            Some("sorcery_timing"),
            &["$bolt.zone = A.graveyard;"],
        ),
        (
            instant,
            None,
            &["$target.power = 1;", "$slash.zone = A.graveyard;"],
        ),
        (
            sorcery,
            Some("sorcery_timing"),
            &["$bolt.zone = A.graveyard;", "$target.damage = 0;"],
        ),
    ]);
}

#[test]
fn slash_expires_at_cleanup_and_mayhem_expires_next_turn() {
    let setup = SLASH.replace(
        "state {",
        "state {\n  card \"Cowl Prowler\" as $draw { owner = B; zone = library; }",
    );
    let cleanup = setup.replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }");
    verify(&[(
        cleanup,
        None,
        &[
            "$target.power = 6;",
            "$target.toughness = 6;",
            "turn.number = 3;",
            "turn.active_player = B;",
        ],
    )]);
    let end_step = setup.replace("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }");
    let expiry = with_actions(
        &end_step,
        "A activate $device ability printed 1 choosing { discard = $slash; };
         A pass priority; B pass priority; B pass priority;
         A cast $slash targeting $target;",
    );
    verify(&[(
        expiry,
        Some("not_in_hand"),
        &["turn.number = 3;", "$slash.zone = A.graveyard;"],
    )]);
}
