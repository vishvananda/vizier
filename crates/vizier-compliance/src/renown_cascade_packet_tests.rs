//! Recipient impact: the eight assigned set cases compose existing shapes only.
//! Owners: `compiler_renown`, `compiler_cascade`, `compiler_activated_regeneration`,
//! vizier-rules action contracts, and vizier-magic cascade/regeneration/combat.
//! Positive proof is set.ARB.demonic-dread and the seven assigned set.ORI cases.
//! Negative proof here rejects blocking, payment and noncreature tap targets;
//! repeated combat, decline, shield consumption and cleanup cover continuations.
//! Every fixture executes natively and through both wire-rounded `PlayerView`
//! views at initial, suspension, payment, zone-change and resolution boundaries.
//! Legal executions also check replay.
//! This source-bound worktree proof does not claim unified product admission.
use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

macro_rules! source {
    ($path:literal) => {
        include_str!(concat!("../../../compliance/cases/sets/", $path, ".mtg"))
    };
}
const DREAD: &str = include_str!("testdata/sets-ARB-demonic-dread-mutation.mtg");
const DISCIPLE: &str = include_str!("testdata/pharika-s-disciple-probe.mtg");
const TROLL: &str = include_str!("testdata/undercity-troll-probe.mtg");
const IRREGULARS: &str = include_str!("testdata/kytheon-s-irregulars-probe.mtg");
const NAMES: &[&str] = &[
    "Demonic Dread",
    "Chaplain's Blessing",
    "Sliver Construct",
    "Gilded Sentinel",
    "Sol Ring",
    "Bane Alley Blackguard",
    "Pharika's Disciple",
    "Akroan Sergeant",
    "War Oracle",
    "Undercity Troll",
    "Murder",
    "Urza's Bauble",
    "Kytheon's Irregulars",
    "Citadel Castellan",
    "Topan Freeblade",
    "Plains",
    "Island",
    "Swamp",
    "Mountain",
    "Forest",
];

fn run(source: &str, rejected: bool) -> ExecutedFixture {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    let compiler = COMPILER.get_or_init(|| CasePackCompiler::for_named_cards(NAMES).unwrap());
    let parsed = parse_input(source, "renown-cascade-packet.mtg").unwrap();
    let names = NAMES
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<Vec<_>>();
    let pack = compiler
        .compile_fixture_with_candidates(&parsed, &names)
        .unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let native = execute_fixture_with_path(
        build_fixture(&input, pack.clone()).unwrap(),
        &input,
        ExecutionPath::Native,
    )
    .unwrap();
    report(&native, input.actions.len(), rejected);
    let recipient = execute_fixture_with_path(
        build_fixture(&input, pack).unwrap(),
        &input,
        ExecutionPath::PlayerView,
    );
    match recipient {
        Ok(recipient) => {
            report(&recipient, input.actions.len(), rejected);
            assert_eq!(native.report.diagnostic, recipient.report.diagnostic);
            if !rejected {
                assert_eq!(
                    observe(&native, &input).unwrap(),
                    observe(&recipient, &input).unwrap()
                );
            }
        }
        Err(error) if rejected => {
            assert_eq!(
                error.kind(),
                crate::ComplianceErrorKind::RecipientRejected,
                "{error:?}"
            );
        }
        Err(error) => panic!("{error:?}\n{source}"),
    }
    native
}

fn report(result: &ExecutedFixture, count: usize, rejected: bool) {
    assert_eq!(
        result.report.category,
        if rejected {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        },
        "{:?}",
        result.report
    );
    assert_eq!(result.report.outcomes.len(), count, "{:?}", result.report);
    assert!(
        result.report.outcomes[..count - 1].iter().all(|o| matches!(
            o.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )),
        "{:?}",
        result.report
    );
    assert_eq!(
        result.report.outcomes.last().unwrap().result(),
        if rejected {
            proto::ActionResult::Rejected
        } else {
            proto::ActionResult::Committed
        }
    );
    if rejected {
        assert_ne!(result.report.diagnostic.as_deref(), Some("no_priority"));
        assert_ne!(result.report.diagnostic.as_deref(), Some("sorcery_timing"));
    } else {
        assert!(result.report.replay_checked);
    }
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(source: &str) -> String {
    let result = run(source, false);
    let input = elaborate_input(
        parse_input(source, "packet.mtg").unwrap(),
        result.fixture.engine.card_pack(),
    )
    .unwrap();
    serialize_observation(&observe(&result, &input).unwrap()).unwrap()
}

fn next_turns(source: &str) -> String {
    source.replace("state {", "state {\n  card \"Island\" as $draw_a { owner = A; zone = library; }\n  card \"Island\" as $draw_b { owner = B; zone = library; }")
}

/// Add `count` more untapped lands for player A; `first` numbers the aliases.
fn more_lands(source: &str, name: &str, first: usize, count: usize) -> String {
    let alias = format!("a_{}", name.to_lowercase());
    let cards = crate::script_permanents::named("A", name, &alias, first..first + count);
    assert!(source.contains("state {"));
    source.replacen("state {", &format!("state {{{cards}"), 1)
}

/// Remove one declared land, or put a different land in its place.
fn swap_land(source: &str, name: &str, index: usize, other: Option<&str>) -> String {
    let alias = format!("$a_{}_{index} ", name.to_lowercase());
    let line = source
        .lines()
        .find(|line| line.contains(&alias))
        .expect("declared land");
    let replacement = other.map_or_else(String::new, |other| {
        line.replace(&format!("card \"{name}\""), &format!("card \"{other}\""))
    });
    let changed = source.replace(line, &replacement);
    assert_ne!(changed, source);
    changed
}

fn cascade_cast_and_blocking_restriction() {
    let text = facts(DREAD);
    assert!(text.contains("$cheap.zone = A.graveyard;"), "{text}");
    let rejected = DREAD.replace("B block [];", "B block [$target -> $attacker];");
    run(&rejected, true);
}

fn cascade_decline_returns_the_hit_to_library() {
    let decline = DREAD.replace("choice 0 = $cheap", "choice 0 = []");
    let text = facts(&decline);
    assert!(text.contains("$cheap.zone = A.library;"), "{text}");
    assert!(text.contains("$dread.zone = A.graveyard;"), "{text}");
}

fn blocking_restriction_expires_and_cascade_preserves_lower_library() {
    // The unexamined lower card remains on top and is drawn next turn.
    let later = DREAD.replace("state {", "state {\n  card \"Island\" as $draw_b { owner = B; zone = library; }")
        .replace("  A attack [$attacker] at B hold;\n  B block [];", "  A attack [] at B;\n  B attack [] at A;\n  A attack [$attacker] at B hold;\n  B block [$target -> $attacker];");
    let text = facts(&later);
    assert!(text.contains("$untouched.zone = A.hand;"), "{text}");
    assert!(text.contains("$attacker.damage = 2;"), "{text}");
    assert!(text.contains("$target.damage = 2;"), "{text}");
}

fn renown_once(source: &str, alias: &str, power: i32, toughness: i32, amount: i32) {
    facts(source);
    let source = next_turns(source);
    let source = actions(
        &source,
        &format!("A attack [${alias}] at B;\nB attack [] at A;\nA attack [${alias}] at B;"),
    );
    let text = facts(&source);
    assert!(
        text.contains(&format!("${alias}.power = {power};")),
        "{text}"
    );
    assert!(
        text.contains(&format!("${alias}.toughness = {toughness};")),
        "{text}"
    );
    assert!(
        text.contains(&format!("${alias}.counter[\"+1/+1\"] = {amount};")),
        "{text}"
    );
    assert!(
        text.contains(&format!("B.life = {};", 20 + amount - 2 * power)),
        "{text}"
    );
    if alias == "oracle" {
        assert!(text.contains("A.life = 27;"), "{text}");
    }
}

fn disciple_renown_once() {
    renown_once(DISCIPLE, "disciple", 3, 4, 1);
}
fn sergeant_renown_once() {
    renown_once(
        include_str!("testdata/akroan-sergeant-probe.mtg"),
        "renowner",
        3,
        3,
        1,
    );
}
fn oracle_renown_once_and_lifelink() {
    renown_once(source!("ORI/war-oracle"), "oracle", 4, 4, 1);
}
fn troll_renown_once() {
    renown_once(TROLL, "renowner", 3, 3, 1);
}
fn irregulars_renown_once() {
    renown_once(IRREGULARS, "irregulars", 5, 4, 1);
}
fn castellan_renown_two_once() {
    renown_once(source!("ORI/citadel-castellan"), "castellan", 4, 5, 2);
}
fn freeblade_renown_once() {
    renown_once(source!("ORI/topan-freeblade"), "freeblade", 3, 3, 1);
}

fn deathtouch_fight_does_not_trigger_renown() {
    let source = actions(
        DISCIPLE,
        "A cast @fight as $fight_spell choosing { target_group 1 = [$disciple]; target_group 2 = [$small]; };",
    );
    let text = facts(&source);
    assert!(text.contains("$disciple.power = 2;"), "{text}");
    assert!(text.contains("$small.zone = B.graveyard;"), "{text}");
}

fn regeneration_taps_and_heals() {
    let text = facts(TROLL);
    assert!(text.contains("$regenerator.tapped = true;"), "{text}");
    assert!(text.contains("$regenerator.damage = 0;"), "{text}");
}

fn regeneration_shields_are_consumed_individually() {
    // Every payment is in the first step, so a declared pool pays it. Lands of
    // several kinds would leave the generic choice to automatic payment.
    let lands_free = TROLL
        .lines()
        .filter(|line| !line.contains(" as $a_forest_"))
        .collect::<Vec<_>>()
        .join("\n");
    assert_ne!(lands_free, TROLL.trim_end_matches('\n'));
    let declared = |pool: &str| {
        lands_free.replacen("state {", &format!("state {{\n  mana A = {{ {pool} }};"), 1)
    };
    let source = actions(
        &declared("green: 3, colorless: 2, black: 4"),
        "A activate $regenerator ability printed 2;\nA cast $destroy_spell targeting $regenerator;\nA cast \"Murder\" as $second_destroy targeting $regenerator;",
    );
    assert!(facts(&source).contains("$regenerator.zone = A.graveyard;"));
    let source = actions(
        &declared("green: 6, colorless: 2, black: 4"),
        "A activate $regenerator ability printed 2;\nA activate $regenerator ability printed 2;\nA cast $destroy_spell targeting $regenerator;\nA choose for $regenerator choice 0 = 1;\nA cast \"Murder\" as $second_destroy targeting $regenerator;",
    );
    assert!(facts(&source).contains("$regenerator.zone = battlefield;"));
}

fn regeneration_expires_at_cleanup() {
    let source = actions(
        &next_turns(TROLL),
        "A activate $regenerator ability printed 2;\nA attack [] at B;\nB attack [] at A;\nA attack [] at B;\nA cast $destroy_spell targeting $regenerator;",
    );
    assert!(facts(&source).contains("$regenerator.zone = A.graveyard;"));
}

fn regeneration_removes_the_attacker_from_combat() {
    let source = actions(
        TROLL,
        "A activate $renowner ability printed 2;\nA attack [$renowner] at B hold;\nB block [];\nA cast $destroy_spell targeting $renowner;",
    );
    let text = facts(&source);
    assert!(text.contains("B.life = 20;"), "{text}");
    assert!(text.contains("$renowner.power = 2;"), "{text}");
}

fn regeneration_requires_three_mana_including_green() {
    run(
        &actions(
            &swap_land(TROLL, "Forest", 3, None),
            "A activate $regenerator ability printed 2;",
        ),
        true,
    );
}

fn irregulars_repeated_taps_require_two_white_and_no_tap_cost() {
    let source = more_lands(IRREGULARS, "Plains", 3, 4);
    let source = actions(
        &source,
        "A attack [$irregulars] at B;\nA activate $irregulars ability printed 2 targeting $target;\nA activate $irregulars ability printed 2 targeting $target;\nA activate $irregulars ability printed 2 targeting $irregulars;",
    );
    let text = facts(&source);
    assert!(text.contains("$target.tapped = true;"), "{text}");
    assert!(text.contains("$irregulars.tapped = true;"), "{text}");
}

fn irregulars_requires_two_white() {
    run(&swap_land(IRREGULARS, "Plains", 2, None), true);
}

fn regeneration_requires_green_not_just_three_mana() {
    run(
        &actions(
            &swap_land(
                &swap_land(
                    &swap_land(TROLL, "Forest", 1, Some("Island")),
                    "Forest",
                    2,
                    Some("Island"),
                ),
                "Forest",
                3,
                Some("Island"),
            ),
            "A activate $regenerator ability printed 2;",
        ),
        true,
    );
}

fn irregulars_rejects_mixed_payment_and_noncreature_target() {
    run(&swap_land(IRREGULARS, "Plains", 2, Some("Island")), true);
    let source = IRREGULARS.replace("state {", "state {\n card \"Urza's Bauble\" as $artifact { owner = B; controller = B; zone = battlefield; }");
    run(
        &actions(
            &source,
            "A activate $irregulars ability printed 2 targeting $artifact;",
        ),
        true,
    );
}

pub(crate) fn assigned_renown_compositions() {
    disciple_renown_once();
    sergeant_renown_once();
    oracle_renown_once_and_lifelink();
    troll_renown_once();
    irregulars_renown_once();
    castellan_renown_two_once();
    freeblade_renown_once();
    deathtouch_fight_does_not_trigger_renown();
}

pub(crate) fn assigned_casting_and_activation_compositions() {
    cascade_cast_and_blocking_restriction();
    cascade_decline_returns_the_hit_to_library();
    regeneration_taps_and_heals();
    regeneration_shields_are_consumed_individually();
    regeneration_removes_the_attacker_from_combat();
    regeneration_requires_three_mana_including_green();
    regeneration_requires_green_not_just_three_mana();
    irregulars_repeated_taps_require_two_white_and_no_tap_cost();
    irregulars_requires_two_white();
    irregulars_rejects_mixed_payment_and_noncreature_target();
}

pub(crate) fn assigned_effect_expiration() {
    blocking_restriction_expires_and_cascade_preserves_lower_library();
    regeneration_expires_at_cleanup();
}
