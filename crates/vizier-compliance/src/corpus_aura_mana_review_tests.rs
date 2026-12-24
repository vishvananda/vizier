//! These cards compose existing source-counter mana, entry-choice protection,
//! attached restrictions and temporary-effect owners; no new representation.
//! The canonical set IDs below and their negative/expiration variants exercise
//! initial views, issued costs, entry suspensions, resolution and cleanup in
//! native and `PlayerView` mode. Unified integration admission remains unverified.
use crate::{CaseCategory, CasePackCompiler, ExecutionPath};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const WALL: &str = include_str!("../../../compliance/cases/sets/MIR/wall-of-roots.mtg");
const WARD: &str = include_str!("testdata/pentarch-ward-probe.mtg");
const WALK: &str = include_str!("testdata/stratus-walk-probe.mtg");
const TOUCH: &str = include_str!("testdata/stupefying-touch-probe.mtg");
const BLESSING: &str = include_str!("testdata/cho-manno-s-blessing-probe.mtg");
const GRIFFIN: &str = include_str!("testdata/screeching-griffin-probe.mtg");
const MONITOR: &str = include_str!("testdata/hall-monitor-probe.mtg");
const MANTLE: &str = include_str!("testdata/keldon-mantle-probe.mtg");

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}",
        source.split_once("actions {").unwrap().0
    )
}
fn append(source: &str, more: &str) -> String {
    format!("{}\n{more}\n}}", source.rsplit_once('}').unwrap().0)
}
fn without_last_action(source: &str) -> String {
    format!("{}\n}}", source.rsplit_once("\n  ").unwrap().0)
}
/// Add `count` more untapped lands for player A; `first` numbers the aliases.
fn more_lands(source: &str, name: &str, first: usize, count: usize) -> String {
    let alias = format!("a_{}", name.to_lowercase());
    let cards = crate::script_permanents::named("A", name, &alias, first..first + count);
    assert!(source.contains("state {"));
    source.replacen("state {", &format!("state {{{cards}"), 1)
}
fn compiler() -> CasePackCompiler {
    CasePackCompiler::for_named_cards(&[
        "Wall of Roots",
        "Charge Through",
        "Pentarch Ward",
        "Stratus Walk",
        "Stupefying Touch",
        "Cho-Manno's Blessing",
        "Screeching Griffin",
        "Hall Monitor",
        "Keldon Mantle",
        "Balduvian Bears",
        "Grizzly Bears",
        "Dwarven Trader",
        "Fault Line",
        "Purelace",
        "Thoughtlace",
        "Deathlace",
        "Chaoslace",
        "Lifelace",
        "Azure Drake",
        "Giant Spider",
        "Murder",
        "Drudge Skeletons",
        "Llanowar Elves",
        "Naturalize",
        "Swords to Plowshares",
        "Urza's Bauble",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap()
}
fn run(compiler: &CasePackCompiler, source: &str, legal: bool, facts: &[&str]) {
    let parsed = crate::parse_input(source, "aura-mana-review").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let executed = match crate::execute_fixture_with_path(fixture, &input, path) {
            Ok(executed) => executed,
            Err(error)
                if !legal
                    && path == ExecutionPath::PlayerView
                    && error.kind() == crate::ComplianceErrorKind::RecipientRejected =>
            {
                // A missing illegal action offer is a rules refusal. Prove the
                // entire preceding recipient sequence still succeeds.
                let mut prefix = input.clone();
                prefix.actions.pop();
                if prefix.actions.is_empty() {
                    continue;
                }
                let fixture = crate::build_fixture(&prefix, pack.clone()).unwrap();
                let accepted = crate::execute_fixture_with_path(fixture, &prefix, path)
                    .unwrap_or_else(|error| panic!("recipient prefix: {error:?}\n{source}"));
                assert_eq!(accepted.report.category, CaseCategory::Legal);
                assert_eq!(accepted.report.outcomes.len(), prefix.actions.len());
                continue;
            }
            Err(error) => panic!("{path:?}: {error:?}\n{source}"),
        };
        assert_eq!(
            executed.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{path:?}: {:?}\n{source}",
            executed.report
        );
        let accepted = if legal {
            input.actions.len()
        } else {
            input.actions.len() - 1
        };
        assert!(
            executed.report.outcomes[..accepted]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    proto::ActionResult::Committed | proto::ActionResult::Suspended
                ))
        );
        if legal {
            assert!(executed.report.replay_checked);
            let output =
                crate::serialize_observation(&crate::observe(&executed, &input).unwrap()).unwrap();
            for fact in facts {
                assert!(
                    crate::player_view_retained_cost_tests::private_fact_matches(&output, fact),
                    "{path:?}: missing {fact}\n{output}\n{source}"
                );
            }
            observations.push(output);
        } else {
            assert_eq!(
                executed.report.outcomes.last().unwrap().result(),
                proto::ActionResult::Rejected
            );
        }
    }
    if legal {
        assert_eq!(observations[0], observations[1]);
    }
}

pub(crate) fn counter_mana_and_block_restrictions() {
    aura_upkeep_packet();
    let compiler = compiler();
    let wall = without_last_action(WALL);
    run(
        &compiler,
        &wall,
        true,
        &[
            "$wall.toughness = 4;",
            "$wall.tapped = false;",
            "$payment.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
        ],
    );
    run(&compiler, WALL, false, &[]);
    run(
        &compiler,
        &actions(
            &WALL.replace(
                "zone = battlefield;",
                "zone = battlefield; controlled_since = before_current_turn;",
            ),
            "A attack [$wall] at B hold;",
        ),
        false,
        &[],
    );
    run(
        &compiler,
        &wall.replace("zone = battlefield;", "zone = battlefield; tapped = true;"),
        true,
        &["$wall.toughness = 4;", "$payment.zone = A.graveyard;"],
    );
    let two = wall.replace("state {", "state {\n card \"Wall of Roots\" as $second { owner = A; controller = A; zone = battlefield; }");
    run(
        &compiler,
        &append(&two, "A activate $second ability printed 2;"),
        true,
        &["$wall.toughness = 4;", "$second.toughness = 4;"],
    );
    // Paying the counter can kill the source without losing the produced mana.
    let payment = "A cast $payment targeting $wall;";
    assert!(wall.contains(payment));
    let lethal = wall
        .replace("zone = battlefield;", "zone = battlefield; damage = 4;")
        .replace(
            "state {",
            "state {\n  card \"Balduvian Bears\" as $survivor { owner = A; controller = A; zone = battlefield; }",
        )
        .replace(payment, "A cast $payment targeting $survivor;");
    run(
        &compiler,
        &lethal,
        true,
        &[
            "$wall.zone = A.graveyard;",
            "$payment.zone = A.graveyard;",
            "$drawn.zone = A.hand;",
        ],
    );
    let reset = wall.replace(
        "state {",
        "state {\n card \"Urza's Bauble\" as $b_draw { owner = B; zone = library; }",
    );
    run(
        &compiler,
        &actions(
            &reset,
            "A activate $wall ability printed 2; A attack [] at B; B attack [] at A; B pass priority; A activate $wall ability printed 2;",
        ),
        true,
        &["$wall.toughness = 3;", "turn.number = 3;"],
    );
    block_restrictions(&compiler);
    restrictions_expire(&compiler);
}

fn block_restrictions(compiler: &CasePackCompiler) {
    for (source, activation, attack, blocked, prefix_facts) in [
        (
            GRIFFIN,
            "A activate $griffin ability printed 2 targeting $blocker;",
            "A attack [$griffin] at B hold;",
            "B block [$blocker -> $griffin];",
            vec!["$griffin.tapped = false;", "stack.objects = [];"],
        ),
        (
            MONITOR,
            "A activate $monitor ability printed 2 targeting $blocker;",
            "A attack [$attacker] at B hold;",
            "B block [$blocker -> $attacker];",
            vec!["$monitor.tapped = true;", "stack.objects = [];"],
        ),
    ] {
        run(compiler, source, false, &[]);
        run(compiler, &actions(source, activation), true, &prefix_facts);
        run(
            compiler,
            &actions(source, &format!("{attack} {blocked}")),
            true,
            &[],
        );
        // Other blockers remain legal. Griffin's restriction is source-relative.
        let other_card = if source == GRIFFIN {
            "Azure Drake"
        } else {
            "Balduvian Bears"
        };
        let other = source.replace(
            "state {",
            &format!("state {{\n card \"{other_card}\" as $other {{ owner = B; controller = B; zone = battlefield; }}"),
        );
        run(
            compiler,
            &actions(
                &other,
                &format!(
                    "{activation} {attack} {}",
                    blocked.replace("$blocker", "$other")
                ),
            ),
            true,
            &[],
        );
    }
    let other_attacker = GRIFFIN.replace("state {", "state {\n card \"Balduvian Bears\" as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        compiler,
        &actions(
            &other_attacker,
            "A activate $griffin ability printed 2 targeting $blocker; A attack [$other] at B hold; B block [$blocker -> $other];",
        ),
        true,
        &[],
    );
    run(
        compiler,
        &actions(
            &GRIFFIN.replace("Azure Drake", "Balduvian Bears"),
            "A attack [$griffin] at B hold; B block [$blocker -> $griffin];",
        ),
        false,
        &[],
    );
    run(
        compiler,
        &actions(
            &MONITOR.replace("red: 2, colorless: 1", "red: 1, colorless: 0"),
            "A activate $monitor ability printed 2 targeting $blocker;",
        ),
        false,
        &[],
    );
    run(
        compiler,
        &actions(
            &MONITOR.replace(
                "controlled_since = 2;",
                "controlled_since = 2; tapped = true;",
            ),
            "A activate $monitor ability printed 2 targeting $blocker;",
        ),
        false,
        &[],
    );
}

fn restrictions_expire(compiler: &CasePackCompiler) {
    let monitor = MONITOR.replace("card \"Balduvian Bears\" as $blocker { owner = B; controller = B;", "card \"Balduvian Bears\" as $blocker { owner = A; controller = A;")
        .replace("state {", "state {\n card \"Balduvian Bears\" as $opponent { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }\n card \"Balduvian Bears\" as $draw { owner = B; zone = library; }");
    run(
        compiler,
        &actions(
            &monitor,
            "A activate $monitor ability printed 2 targeting $blocker; A attack [] at B; B attack [$opponent] at A hold; A block [$blocker -> $opponent];",
        ),
        true,
        &["turn.number = 3;", "A.life = 20;"],
    );
    // Test the same Griffin, since another attacker is never restricted.
    let griffin = GRIFFIN.replace("state {", "state {\n card \"Balduvian Bears\" as $draw_a { owner = A; zone = library; }\n card \"Balduvian Bears\" as $draw_b { owner = B; zone = library; }");
    run(
        compiler,
        &actions(
            &griffin,
            "A activate $griffin ability printed 2 targeting $blocker; A attack [] at B; B attack [] at A; A attack [$griffin] at B hold; B block [$blocker -> $griffin];",
        ),
        true,
        &[
            "turn.number = 4;",
            "B.life = 20;",
            "$griffin.zone = A.graveyard;",
        ],
    );
}

fn absent_keyword(compiler: &CasePackCompiler, source: &str, alias: &str, keyword: &str) {
    let parsed = crate::parse_input(source, "expired-keyword").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let keyword = pack.catalog().registries.keywords.id_for(keyword).unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let executed = crate::execute_fixture_with_path(fixture, &input, path).unwrap();
        assert_eq!(executed.report.category, CaseCategory::Legal);
        let engine = &executed.fixture.engine;
        let aliases = crate::observe::live_aliases(engine, &executed.lineages);
        assert!(
            !engine
                .current_characteristics(aliases[alias])
                .unwrap()
                .keywords
                .contains(&keyword)
        );
    }
}

pub(crate) fn aura_choices_and_restrictions() {
    let compiler = compiler();
    for (source, alias, caster, target_probe) in [
        (
            WARD,
            "ward",
            "A",
            "A pass priority; B cast $white_spell targeting $bear;",
        ),
        (
            BLESSING,
            "blessing",
            "B",
            "B cast $white_spell targeting $bear;",
        ),
    ] {
        run(
            &compiler,
            source,
            true,
            &[
                &format!("${alias}.zone = battlefield;"),
                "$bear.damage = 0;",
            ],
        );
        let (prefix, _) = source
            .split_once(&format!("  {caster} cast @white_damage as $damage"))
            .unwrap();
        let negative = format!("{prefix}  {target_probe}\n}}").replace(
            "card @white_spell as $white_spell",
            "card \"Swords to Plowshares\" as $white_spell",
        );
        run(&compiler, &negative, false, &[]);
        run(
            &compiler,
            &negative.replace("choice 0 = 1", "choice 0 = 4"),
            true,
            &["$bear.zone = exile;"],
        );
        for (color, ordinal) in [("blue", 2), ("black", 3), ("red", 4), ("green", 5)] {
            let colored = source
                .replace("choice 0 = 1", &format!("choice 0 = {ordinal}"))
                .replace("colors = [white]", &format!("colors = [{color}]"));
            run(
                &compiler,
                &colored,
                true,
                &[
                    "$bear.damage = 0;",
                    &format!("${alias}.zone = battlefield;"),
                ],
            );
        }
        run(
            &compiler,
            &source.replace("choice 0 = 1", "choice 0 = 4"),
            true,
            &["$bear.damage = 1;"],
        );
    }
    let flying_walk = WALK.replace(
        "card @attacker as $attacker",
        r#"card "Azure Drake" as $attacker"#,
    );
    run(
        &compiler,
        &flying_walk,
        true,
        &[
            "$drawn.zone = A.hand;",
            "$bear.damage = 2;",
            "$attacker.damage = 2;",
        ],
    );
    run(&compiler, WALK, false, &[]);
    // Reach is not flying: it does not satisfy this Aura's blocking restriction.
    run(
        &compiler,
        &flying_walk.replace(
            r#"card "Azure Drake" as $attacker"#,
            r#"card "Giant Spider" as $attacker"#,
        ),
        false,
        &[],
    );
    let flying_attack = WALK.replace(
        "card @bear as $bear { owner = B; controller = B;",
        "card @bear as $bear { owner = A; controller = A; controlled_since = before_current_turn;",
    ).replace(
        "card @attacker as $attacker { owner = A; controller = A;",
        "card @attacker as $attacker { owner = B; controller = B;",
    );
    let cast = "A cast $walk targeting $bear; A pass priority; B pass priority;";
    run(
        &compiler,
        &actions(
            &flying_attack,
            &format!("{cast} A attack [$bear] at B hold; B block [$attacker -> $bear];"),
        ),
        false,
        &[],
    );
    touch_restriction(&compiler);
}

fn touch_restriction(compiler: &CasePackCompiler) {
    let touch = without_last_action(TOUCH);
    run(
        compiler,
        &touch,
        true,
        &["$touch.zone = battlefield;", "$drawn.zone = A.hand;"],
    );
    run(compiler, TOUCH, false, &[]);
    let mana = touch.replace(
        "card @regenerator as $creature {",
        "card \"Llanowar Elves\" as $creature { controlled_since = before_current_turn;",
    );
    run(
        compiler,
        &append(&mana, "A activate $creature ability printed 1;"),
        false,
        &[],
    );
    run(
        compiler,
        &actions(&mana, "A activate $creature ability printed 1;"),
        true,
        &["$creature.tapped = true;"],
    );
    let removal = touch.replace(
        "blue: 1, colorless: 1, black: 1",
        "blue: 1, colorless: 2, black: 1, green: 1",
    );
    run(
        compiler,
        &append(
            &removal,
            "A cast \"Naturalize\" as $remove targeting $touch; A activate $creature ability printed 1;",
        ),
        true,
        &[
            "$touch.zone = A.graveyard;",
            "$creature.zone = battlefield;",
        ],
    );
    let other = touch.replace(
        "state {",
        "state {\n card \"Drudge Skeletons\" as $other { owner = A; controller = A; zone = battlefield; }",
    );
    run(
        compiler,
        &append(&other, "A activate $other ability printed 1;"),
        true,
        &["$touch.zone = battlefield;"],
    );
}

pub(crate) fn mantle_duration_and_repeat() {
    let compiler = compiler();
    run(
        &compiler,
        MANTLE,
        true,
        &[
            "B.life = 19;",
            "$creature.power = 3;",
            "$creature.tapped = true;",
            "$creature.damage = 0;",
        ],
    );
    run(
        &compiler,
        &append(
            &more_lands(&more_lands(MANTLE, "Swamp", 3, 2), "Island", 2, 1),
            "A cast \"Murder\" as $again targeting $creature;",
        ),
        true,
        &[
            "$creature.zone = A.graveyard;",
            "$mantle.zone = A.graveyard;",
        ],
    );
    let repeated = more_lands(MANTLE, "Mountain", 3, 1);
    run(
        &compiler,
        &actions(
            &repeated,
            "A cast $mantle targeting $creature; A activate $mantle ability printed 3; A activate $mantle ability printed 3;",
        ),
        true,
        &["$creature.power = 4;"],
    );
    let ending = MANTLE.replace(
        "state {",
        "state {\n card \"Balduvian Bears\" as $draw { owner = B; zone = library; }",
    );
    let expired = actions(
        &ending,
        "A cast $mantle targeting $creature; A activate $mantle ability printed 3; A activate $mantle ability printed 4; A attack [] at B; B attack [] at A;",
    );
    run(
        &compiler,
        &expired,
        true,
        &["$creature.power = 2;", "turn.number = 3;"],
    );
    absent_keyword(&compiler, &expired, "creature", "Trample");
}

fn aura_upkeep_packet() {
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap();
    for (source, checks) in [
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-upkeep-modal.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-upkeep-modal.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-payment-combat.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-payment-combat.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-upkeep-reveal-land.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-upkeep-reveal-land.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-upkeep.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-upkeep.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-aura-leaves.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-aura-leaves.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-condition-fails.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-condition-fails.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-reveal-modifier-expires.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-reveal-modifier-expires.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-reveal-empty-library.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-reveal-empty-library.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-combat-other-blocker.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-combat-other-blocker.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-combat-attacker-paid.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-combat-attacker-paid.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-combat-attacker-declined.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-combat-attacker-declined.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-activation-filters.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-activation-filters.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-modal-rejects-creature.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-modal-rejects-creature.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-rejects-artifact.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-equipment-rejects-artifact.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-payment-rejects-artifact.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-payment-rejects-artifact.check"
            ),
        ),
        (
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-reveal-rejects-artifact.mtg"
            ),
            include_str!(
                "../../../compliance/cases/foundation/05-effects/attached-reveal-rejects-artifact.check"
            ),
        ),
    ] {
        let facts = checks
            .lines()
            .filter(|line| *line != "legal;" && *line != "illegal;" && !line.is_empty())
            .collect::<Vec<_>>();
        run(&compiler, source, checks.starts_with("legal;"), &facts);
    }
}

#[test]
fn power_artifact_funds_the_exact_five_colorless_symbol_probe() {
    let compiler =
        crate::CasePackCompiler::for_named_cards(&["Power Artifact", "Basalt Monolith"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/power-artifact-five-colorless-original.mtg"),
        include_str!("testdata/power-artifact-five-colorless-original.check"),
    );
}

#[test]
fn instant_ramen_sacrifice_detaches_tap_witness() {
    let compiler =
        crate::CasePackCompiler::for_named_cards(&["Instant Ramen", "Urza's Bauble"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/instant-ramen-attached-tap-original.mtg"),
        include_str!("testdata/instant-ramen-attached-tap-original.check"),
    );
}

// The old hypothetical artifact sets base power only and requires flying.
// The printed Catapult covers the flying restriction; retain the exact layer
// interaction separately.
#[test]
fn beetleform_base_power_probe_is_retained_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "beetleform-mage-base-power-original",
        include_bytes!("testdata/beetleform-mage-base-power-original.mtg").as_slice(),
        include_str!("testdata/beetleform-mage-base-power-original.check"),
    )]);
}

// The original colorless Auras and damage filters do not appear on printed
// cards. Keep their exact facts alongside the printed recoloring cases.
#[test]
fn original_colorless_aura_protection_cases_agree_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "voice-of-truth-migration-original",
            include_bytes!("testdata/voice-of-truth-migration-original.mtg").as_slice(),
            include_str!("testdata/voice-of-truth-migration-original.check"),
        ),
        (
            "voice-of-duty-migration-original",
            include_bytes!("testdata/voice-of-duty-migration-original.mtg").as_slice(),
            include_str!("testdata/voice-of-duty-migration-original.check"),
        ),
        (
            "voice-of-reason-migration-original",
            include_bytes!("testdata/voice-of-reason-migration-original.mtg").as_slice(),
            include_str!("testdata/voice-of-reason-migration-original.check"),
        ),
        (
            "duskrider-falcon-migration-original",
            include_bytes!("testdata/duskrider-falcon-migration-original.mtg").as_slice(),
            include_str!("testdata/duskrider-falcon-migration-original.check"),
        ),
    ]);
}

// The printed Bad Moon has one color-word occurrence. Retain the exact
// two-occurrence witness independently of its printed entry/spell controls.
#[test]
fn original_alter_reality_replaces_both_color_word_occurrences() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "alter-reality-migration-original",
        include_bytes!("testdata/alter-reality-migration-original.mtg").as_slice(),
        include_str!("testdata/alter-reality-migration-original.check"),
    )]);
}
