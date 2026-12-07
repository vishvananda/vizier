// Recipient review: these eight set cases compose existing static selectors,
// tap-selected-permanent costs, land-entry damage, draw triggers and turn pumps.
// The compiler changes recognition and self-reference rendering; it introduces
// no representation, visibility, capture, continuation or action shape.
// Native proof: the assigned set cases, linked foundation cases and the
// positive/negative cases below exercise payment, resolution and zone changes.
// PlayerView support remains unverified on this base; native replay is not
// recipient admission at initial, payment, targeting or resolution boundaries.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const AZAMI: &str = include_str!("testdata/azami-lady-of-scrolls-probe.mtg");
const SETON: &str = include_str!("../../../compliance/cases/sets/ODY/seton-krosan-protector.mtg");
const SUN: &str = include_str!("testdata/sun-quan-lord-of-wu-probe.mtg");
const THRISS: &str = include_str!("testdata/sets-JUD-thriss-nantuko-primus-mutation.mtg");
const LYLA: &str = include_str!("testdata/lyla-holographic-assistant-probe.mtg");
const ZOZU: &str = include_str!("testdata/sets-CHK-zo-zu-the-punisher-mutation.mtg");
const KAERVEK: &str = include_str!("testdata/sets-M21-kaervek-the-spiteful-mutation.mtg");
const NIGHT: &str = include_str!("testdata/sets-CHK-night-of-souls-betrayal-mutation.mtg");

fn compiler() -> CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER
        .get_or_init(|| {
            CasePackCompiler::for_named_cards(&[
                "Azami, Lady of Scrolls",
                "Seton, Krosan Protector",
                "Sun Quan, Lord of Wu",
                "Shu Cavalry",
                "Thriss, Nantuko Primus",
                "Lyla, Holographic Assistant",
                "Demystify",
                "Murder",
                "Reach Through Mists",
                "Urza's Bauble",
                "Zo-Zu the Punisher",
                "Kaervek, the Spiteful",
                "Night of Souls' Betrayal",
                "Plains",
                "Island",
                "Swamp",
                "Mountain",
                "Forest",
            ])
            .unwrap()
        })
        .clone()
}

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{\n{actions}\n}}\n",
        source.split_once("actions {").unwrap().0
    )
}

fn run(source: &str, expected: CaseCategory) -> String {
    let parsed = parse_input(source, "legendary-static-packet.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, expected, "{:?}", executed.report);
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let prior = executed.report.outcomes.len().saturating_sub(1);
    assert!(executed.report.outcomes[..prior].iter().all(|outcome| {
        matches!(
            outcome.result(),
            proto::ActionResult::Committed | proto::ActionResult::Suspended
        )
    }));
    if expected == CaseCategory::Legal {
        assert!(executed.report.replay_checked);
    } else {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn selected_tap_costs_enforce_subtype_controller_and_untapped() {
    for (source, subject, cost, wrong) in [
        (AZAMI, "azami", "wizard", "nonwizard"),
        (SETON, "seton", "druid", "non_druid"),
    ] {
        let cast = format!("A cast ${subject};\nA cast ${cost};");
        for (fixture, selected) in [
            (source.to_owned(), wrong),
            (source.replace(&format!("as ${cost} {{ owner = A; zone = hand; }}"),
                &format!("as ${cost} {{ owner = B; controller = B; zone = battlefield; }}")), cost),
            (source.replace(&format!("as ${cost} {{ owner = A; zone = hand; }}"),
                &format!("as ${cost} {{ owner = A; controller = A; zone = battlefield; tapped = true; }}")), cost),
        ] {
            let setup = if selected == wrong { cast.as_str() } else {
                // The selected cost permanent is already on the battlefield.
                ""
            };
            let subject_cast = format!("A cast ${subject};");
            let setup = if setup.is_empty() { subject_cast.as_str() } else { setup };
            run(&actions(&fixture, &format!("{setup}\nA activate ${subject} ability printed 1 choosing {{ sacrifice = ${selected}; }};")), CaseCategory::Illegal);
        }
        let repeated = format!(
            "{cast}\nA activate ${subject} ability printed 1 choosing {{ sacrifice = ${cost}; }};\nA activate ${subject} ability printed 1 choosing {{ sacrifice = ${cost}; }};"
        );
        run(&actions(source, &repeated), CaseCategory::Illegal);
    }
    let text = run(AZAMI, CaseCategory::Legal);
    assert!(text.contains("A.cards_drawn = 2;"));
    assert!(text.contains("$azami.tapped = true;"));
    assert!(text.contains("$wizard.zone = battlefield;"));
    let text = run(SETON, CaseCategory::Legal);
    assert!(text.contains("$proof.zone = battlefield;"));
    assert!(text.contains("$proof.power = 3;"));
    assert!(text.contains("$druid.tapped = true;"));
    assert!(text.contains("$seton.tapped = true;"));
}

fn horsemanship_grant_includes_source_and_uses_controller() {
    run(SUN, CaseCategory::Illegal);
    run(
        &SUN.replace("$opposing -> $sun_quan", "$opposing -> $friendly"),
        CaseCategory::Illegal,
    );
    let mounted = SUN.replace(
        "card \"Balduvian Bears\" as $opposing",
        "card \"Shu Cavalry\" as $opposing",
    );
    run(&mounted, CaseCategory::Legal);
    let opposing = SUN
        .replace("active = A", "active = B")
        .replace("upcoming = [B, A]", "upcoming = [A, B]")
        .replace("as $opposing { owner = B; controller = B; zone = battlefield; }", "as $opposing { owner = B; controller = B; zone = battlefield; controlled_since = before_current_turn; }");
    run(
        &actions(
            &opposing,
            "B attack [$opposing] at A hold;\nA block [$friendly -> $opposing];",
        ),
        CaseCategory::Legal,
    );
}

fn thriss_pump_amount_duration_and_payment_are_independent() {
    let main = THRISS.replace(
        "phase = ending; step = end;",
        "phase = precombat_main; step = none;",
    );
    let text = run(&main, CaseCategory::Legal);
    assert!(text.contains("$target.power = 7;"));
    assert!(text.contains("$target.toughness = 7;"));
    assert!(text.contains("$thriss.tapped = true;"));
    let text = run(THRISS, CaseCategory::Legal);
    assert!(text.contains("$target.power = 2;"));
    assert!(text.contains("turn.number = 3;"));
    run(
        &actions(
            &main.replace("green: 1", "blue: 1"),
            "A activate $thriss ability printed 1 targeting $target;",
        ),
        CaseCategory::Illegal,
    );
    run(
        &actions(
            &main.replace("controlled_since = before_current_turn;", "tapped = true;"),
            "A activate $thriss ability printed 1 targeting $target;",
        ),
        CaseCategory::Illegal,
    );
    let text = run(
        &actions(
            &main,
            "A activate $thriss ability printed 1 targeting $thriss;",
        ),
        CaseCategory::Legal,
    );
    assert!(text.contains("$thriss.power = 10;"));
    assert!(text.contains("$thriss.toughness = 10;"));
}

fn draw_trigger_targets_any_creature_and_ignores_opponent_draws() {
    let text = run(LYLA, CaseCategory::Legal);
    assert!(text.contains("$target.counter[\"+1/+1\"] = 1;"));
    let opponent = LYLA
        .replace("as $drawn { owner = A;", "as $drawn { owner = B;")
        .replace("as $spell { owner = A;", "as $spell { owner = B;")
        .replace("mana A = { blue: 1 };", "mana B = { blue: 1 };");
    let text = run(
        &actions(&opponent, "A pass priority;\nB cast $spell;"),
        CaseCategory::Legal,
    );
    assert!(text.contains("B.cards_drawn = 1;"));
    assert!(!text.contains("$target.counter[\"+1/+1\"] = 1;"));
    assert!(text.contains("stack.objects = [];"));
    let text = run(
        &LYLA.replace("choice 0 = $target", "choice 0 = $lyla"),
        CaseCategory::Legal,
    );
    assert!(text.contains("$lyla.counter[\"+1/+1\"] = 1;"));
}

fn targeted_draw_trigger_checks_targets_and_survives_source_departure() {
    let source = LYLA
        .replace("mana A = { blue: 1 };", "mana A = { blue: 1, black: 2, colorless: 1 };")
        .replace("state {", "state {\n card \"Murder\" as $removal { owner = A; zone = hand; }\n card \"Urza's Bauble\" as $artifact { owner = A; zone = battlefield; }");
    run(
        &actions(
            &source,
            "A cast $spell hold;\nA pass priority;\nB pass priority;\nA choose for $lyla choice 0 = $artifact;",
        ),
        CaseCategory::Illegal,
    );
    for (removed, counter) in [("target", false), ("lyla", true)] {
        let text = run(
            &actions(
                &source,
                &format!(
                    "A cast $spell hold;\nA pass priority;\nB pass priority;\nA choose for $lyla choice 0 = $target;\nA cast $removal targeting ${removed} hold;\nA pass priority;\nB pass priority;\nA pass priority;\nB pass priority;"
                ),
            ),
            CaseCategory::Legal,
        );
        assert!(text.contains(&format!("${removed}.zone = A.graveyard;")));
        assert_eq!(text.contains("$target.counter[\"+1/+1\"] = 1;"), counter);
        assert!(text.contains("stack.objects = [];"));
    }
    let twice = LYLA
        .replace("mana A = { blue: 1 };", "mana A = { blue: 2 };\n card \"Reach Through Mists\" as $second_spell { owner = A; zone = hand; }\n card \"Urza's Bauble\" as $second_drawn { owner = A; zone = library; }");
    let mut sequence = LYLA
        .split_once("actions {")
        .unwrap()
        .1
        .trim()
        .trim_end_matches('}')
        .replace("A cast $spell targeting A hold;", "A cast $spell hold;");
    sequence.push_str("A cast $second_spell hold;\nA pass priority;\nB pass priority;\nA choose for $lyla choice 0 = $target;\nA pass priority;\nB pass priority;");
    let text = run(&actions(&twice, &sequence), CaseCategory::Legal);
    assert!(text.contains("$target.counter[\"+1/+1\"] = 2;"));
    assert!(text.contains("A.cards_drawn = 2;"));
}

fn land_entry_damage_tracks_land_controller_on_both_sides() {
    let text = run(ZOZU, CaseCategory::Legal);
    assert!(text.contains("B.life = 18;"));
    assert!(text.contains("A.life = 20;"));
    let own = ZOZU
        .replace("active = B", "active = A")
        .replace("upcoming = [A, B]", "upcoming = [B, A]")
        .replace(
            "holder = B; started_with = B",
            "holder = A; started_with = A",
        )
        .replace(
            "as $land { owner = B; controller = B; zone = B.hand; }",
            "as $land { owner = A; controller = A; zone = A.hand; }",
        );
    let text = run(
        &actions(&own, "A play $land;\nA pass priority;\nB pass priority;"),
        CaseCategory::Legal,
    );
    assert!(text.contains("A.life = 18;"));
    assert!(text.contains("B.life = 20;"));
}

fn static_weakening_is_global_and_excludes_only_its_own_instance() {
    let text = run(KAERVEK, CaseCategory::Legal);
    assert!(text.contains("$kaervek.power = 2;"));
    assert!(text.contains("$second.power = 2;"));
    assert!(text.contains("$friendly.power = 0;"));
    let single = KAERVEK.replace("  card \"Kaervek, the Spiteful\" as $second { owner = B; controller = B; zone = battlefield; }\n", "");
    let text = run(&single, CaseCategory::Legal);
    assert!(text.contains("$kaervek.power = 3;"));
    assert!(text.contains("$kaervek.toughness = 2;"));
    let text = run(NIGHT, CaseCategory::Legal);
    assert!(text.contains("$friendly.power = 1;"));
    assert!(text.contains("$opposing.power = 1;"));
    assert!(text.contains("$small.zone = B.graveyard;"));
    for (source, spell, payment, target, power) in [
        (NIGHT, "Demystify", "white: 1", "betrayal", 2),
        (KAERVEK, "Murder", "black: 2, colorless: 1", "kaervek", 1),
    ] {
        let removed = source.replacen(
            "state {",
            &format!("state {{\n  mana A = {{ {payment} }};"),
            1,
        );
        let text = run(
            &actions(
                &removed,
                &format!("A cast \"{spell}\" as $removal targeting ${target};"),
            ),
            CaseCategory::Legal,
        );
        assert!(text.contains(&format!("${target}.zone = A.graveyard;")));
        assert!(text.contains(&format!("$friendly.power = {power};")));
    }
}

pub(crate) fn assert_packet_behavior() {
    selected_tap_costs_enforce_subtype_controller_and_untapped();
    horsemanship_grant_includes_source_and_uses_controller();
    thriss_pump_amount_duration_and_payment_are_independent();
    draw_trigger_targets_any_creature_and_ignores_opponent_draws();
    targeted_draw_trigger_checks_targets_and_survives_source_departure();
    land_entry_damage_tracks_land_controller_on_both_sides();
    static_weakening_is_global_and_excludes_only_its_own_instance();
}
