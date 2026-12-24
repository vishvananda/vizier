//! Recipient impact: these cards compose existing combat keywords, X entry counters,
//! Phyrexian costs, transform, prowess, attacking selectors and unearth shapes.
//! Shared owners are `compiler_source_counters_programs`, compiler keyword lowering,
//! transform/unearth actions, cast triggers and continuous combat selectors.
//! Positive/negative proof is in the eight assigned set cases and the tests below,
//! plus `foundation.combat.flying_rejects_ground_blocker`,
//! `foundation.combat.haste_attacks_immediately`, `foundation.effects.unearth_*` and
//! `foundation.effects.static_attacking_buff`. No recipient representation changes.
//! Native evidence covers entry, payment, resolution, combat, departure and expiry.
//! Unified integration recipient admission remains unverified.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const DEVASTATOR: &str = include_str!("../../../compliance/cases/sets/DMU/shivan-devastator.mtg");
const DRAKE: &str = include_str!("../../../compliance/cases/sets/ARB/sewn-eye-drake.mtg");
const ARTISAN: &str =
    include_str!("../../../compliance/cases/sets/MOM/harried-artisan-phyrexian-skyflayer.mtg");
const MAGE: &str = include_str!("../../../compliance/cases/sets/OGW/stormchaser-mage.mtg");
const MAGE_ORIGINAL: &str = include_str!("testdata/ogw-stormchaser-mage-original.mtg");
const THUNDER: &str = include_str!("../../../compliance/cases/sets/ALA/hell-s-thunder.mtg");
const NOBILIS: &str = include_str!("../../../compliance/cases/sets/EVE/nobilis-of-war.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Shivan Devastator",
            "Sewn-Eye Drake",
            "Silent Observer",
            "Harried Artisan // Phyrexian Skyflayer",
            "Stormchaser Mage",
            "Goblin Bombardment",
            "Hell's Thunder",
            "Scion of Ugin",
            "Unsummon",
            "Wasp Lancer",
            "Vassal Soul",
            "Nobilis of War",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, count: usize, category: CaseCategory) -> String {
    let mut parsed = parse_input(source, "flying-haste-packet.mtg").unwrap();
    parsed.actions.truncate(count);
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let executed = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(
        executed.report.category, category,
        "{source}\n{:?}",
        executed.report
    );
    assert_eq!(executed.report.outcomes.len(), input.actions.len());
    let preceding = input.actions.len() - usize::from(category == CaseCategory::Illegal);
    assert!(
        executed.report.outcomes[..preceding].iter().all(|outcome| {
            matches!(
                outcome.result(),
                proto::ActionResult::Committed | proto::ActionResult::Suspended
            )
        }),
        "{:?}",
        executed.report
    );
    if category == CaseCategory::Illegal {
        assert_eq!(
            executed.report.outcomes.last().unwrap().result(),
            proto::ActionResult::Rejected
        );
    } else {
        assert!(executed.report.replay_checked);
    }
    if category == CaseCategory::Illegal {
        return String::new();
    }
    serialize_observation(&observe(&executed, &input).unwrap()).unwrap()
}

fn actions(source: &str, body: &str) -> String {
    format!(
        "{}actions {{ {body} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}: {output}"
        );
    }
}

pub(crate) fn catalog_flying_rejects_ground_and_accepts_flying_and_reach() {
    for name in [
        "Shivan Devastator",
        "Sewn-Eye Drake",
        "Stormchaser Mage",
        "Hell's Thunder",
        "Wasp Lancer",
        "Vassal Soul",
        "Nobilis of War",
        "Harried Artisan // Phyrexian Skyflayer",
    ] {
        for keyword in [None, Some("flying"), Some("reach")] {
            let source = format!(
                r#"
compliance = 3;
id = "test.packet_flying";
case = "Catalog evasion admits only flying or reach blockers";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {{
  card @blocker {{ name = "Generic Evasion Blocker"; types = [creature];
    power = 0; toughness = 10; {}
  }}
}}
state {{
  mana A = {{ colorless: 3, white: 1 }};
  card "{name}" as $flyer {{ owner = A; controller = A; zone = battlefield;
    controlled_since = before_current_turn; counters = {{ "+1/+1": 3 }};
  }}
  card @blocker as $blocker {{ owner = B; controller = B; zone = battlefield; }}
}}
actions {{
  {}
  A attack [$flyer] at B hold;
  B block [$blocker -> $flyer];
}}
"#,
                keyword.map_or_else(String::new, |k| format!("abilities {{ keyword {k}; }}")),
                if name.starts_with("Harried Artisan") {
                    "A activate $flyer ability printed 2;"
                } else {
                    ""
                }
            );
            run(
                &source,
                usize::MAX,
                if keyword.is_some() {
                    CaseCategory::Legal
                } else {
                    CaseCategory::Illegal
                },
            );
        }
    }
}

pub(crate) fn artisan_front_haste_both_payments_and_sorcery_restriction() {
    facts(
        &run(
            &actions(ARTISAN, "A cast $artisan; A attack [$artisan] at B;"),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["B.life = 18;", "$artisan.name = \"Harried Artisan\";"],
    );
    for (mana, life) in [
        ("colorless: 5, red: 1", "A.life = 18;"),
        ("colorless: 5, red: 1, white: 1", "A.life = 20;"),
    ] {
        let source = ARTISAN.replace("colorless: 5, red: 1", mana);
        facts(
            &run(&source, usize::MAX, CaseCategory::Legal),
            &[
                life,
                "$artisan.name = \"Phyrexian Skyflayer\";",
                "$artisan.power = 3;",
                "$artisan.toughness = 4;",
            ],
        );
    }
    for body in [
        "A cast $artisan; A attack [] at B hold; A activate $artisan ability printed 2;",
        "A cast $artisan; A activate $artisan ability printed 2 hold; A activate $artisan ability printed 2;",
    ] {
        let source = actions(&ARTISAN.replace("colorless: 5", "colorless: 8"), body);
        run(&source, usize::MAX, CaseCategory::Illegal);
    }
    let short = ARTISAN.replace("colorless: 5", "colorless: 4");
    run(
        &actions(
            &short,
            "A cast $artisan; A activate $artisan ability printed 2;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let low_life = ARTISAN.replace("life = 20", "life = 1");
    run(
        &actions(
            &low_life,
            "A cast $artisan; A activate $artisan ability printed 2;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let colored = low_life.replace("red: 1", "red: 1, white: 1");
    facts(
        &run(&colored, usize::MAX, CaseCategory::Legal),
        &["A.life = 1;", "$artisan.name = \"Phyrexian Skyflayer\";"],
    );
    let opponent_turn = ARTISAN
        .replace("active = A", "active = B")
        .replace("zone = A.hand", "zone = battlefield");
    run(
        &actions(&opponent_turn, "A activate $artisan ability printed 2;"),
        usize::MAX,
        CaseCategory::Illegal,
    );
}

pub(crate) fn prowess_repeats_only_for_own_noncreatures_and_expires() {
    let source = MAGE_ORIGINAL
        .replace("red: 2", "red: 3")
        .replace("state {", "state {\n  mana B = { red: 1 };\n");
    // A second catalog creature must not trigger the first Mage's prowess.
    let creature = source
        .replace("zone = A.hand; }", "zone = A.hand; }\n  card \"Stormchaser Mage\" as $second { owner = A; zone = A.hand; }")
        .replace("blue: 1", "blue: 2");
    facts(
        &run(
            &actions(&creature, "A cast $mage; A cast $second;"),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$mage.power = 1;", "$mage.toughness = 3;"],
    );
    let repeated = actions(
        &source,
        "A cast $mage; A cast @enchantment as $one; A cast @enchantment as $two;",
    );
    facts(
        &run(&repeated, usize::MAX, CaseCategory::Legal),
        &["$mage.power = 3;", "$mage.toughness = 5;"],
    );
    let opponent = actions(
        &source.replace("types = [enchantment];", "types = [instant];"),
        "A cast $mage; A pass priority; B cast @enchantment as $opponent;",
    );
    facts(
        &run(&opponent, usize::MAX, CaseCategory::Legal),
        &["$mage.power = 1;", "$mage.toughness = 3;"],
    );
    facts(
        &run(MAGE, usize::MAX, CaseCategory::Legal),
        &["B.life = 18;", "$mage.power = 1;", "$mage.toughness = 3;"],
    );
}

pub(crate) fn nobilis_buffs_only_own_attackers_including_itself() {
    facts(
        &run(
            &NOBILIS.replace("at B;", "at B hold;"),
            1,
            CaseCategory::Legal,
        ),
        &[
            "$nobilis.power = 5;",
            "$nobilis.toughness = 4;",
            "$teammate.power = 4;",
            "$teammate.toughness = 2;",
            "$bench.power = 2;",
            "$opponent.power = 3;",
        ],
    );
    facts(
        &run(NOBILIS, usize::MAX, CaseCategory::Legal),
        &[
            "B.life = 11;",
            "$nobilis.power = 3;",
            "$teammate.power = 2;",
            "$bench.power = 2;",
        ],
    );
}

pub(crate) fn devastator_uses_each_announced_x_including_zero() {
    for (x, zone) in [
        (0, "$dragon.zone = A.graveyard;"),
        (1, "$dragon.zone = battlefield;"),
        (3, "$dragon.zone = battlefield;"),
    ] {
        let source = actions(
            DEVASTATOR,
            &format!("A cast \"Shivan Devastator\" as $dragon choosing {{ variable x = {x}; }};"),
        );
        let output = run(&source, usize::MAX, CaseCategory::Legal);
        facts(&output, &[zone]);
        if x > 0 {
            facts(
                &output,
                &[
                    &format!("$dragon.counter[\"+1/+1\"] = {x};"),
                    &format!("$dragon.power = {x};"),
                    &format!("$dragon.toughness = {x};"),
                ],
            );
        }
    }
    let multiple = actions(
        &DEVASTATOR.replace("colorless: 3, red: 1", "colorless: 4, red: 2"),
        "A cast \"Shivan Devastator\" as $small choosing { variable x = 1; }; \
         A cast \"Shivan Devastator\" as $large choosing { variable x = 3; };",
    );
    facts(
        &run(&multiple, usize::MAX, CaseCategory::Legal),
        &[
            "$small.counter[\"+1/+1\"] = 1;",
            "$small.power = 1;",
            "$small.toughness = 1;",
            "$large.counter[\"+1/+1\"] = 3;",
            "$large.power = 3;",
            "$large.toughness = 3;",
        ],
    );
    for source in [DRAKE.to_owned(), DRAKE.replace("blue: 1", "red: 1")] {
        facts(
            &run(&source, usize::MAX, CaseCategory::Legal),
            &["$blocker.damage = 3;"],
        );
    }
}

pub(crate) fn unearth_end_step_departure_and_timing_use_the_catalog_ability() {
    facts(
        &run(
            &actions(
                THUNDER,
                "A cast \"Hell's Thunder\" as $cast; A attack [$cast] at B;",
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["B.life = 16;", "$cast.zone = battlefield;"],
    );
    for order in ["[1, 2, 3]", "[3, 2, 1]"] {
        facts(
            &run(
                &THUNDER.replace("[1, 2, 3]", order),
                usize::MAX,
                CaseCategory::Legal,
            ),
            &[
                "$normal.zone = A.graveyard;",
                "$unearth_leaves.zone = exile;",
                "$unearth_end.zone = exile;",
            ],
        );
    }
    // Untapped lands keep the later cost payable, so only timing refuses it.
    let lands = crate::script_permanents::named("A", "Mountain", "a_mountain", 1..=6);
    let timing = actions(
        &THUNDER.replacen("state {", &format!("state {{{lands}"), 1),
        "A attack [] at B hold; A activate $unearth_leaves ability printed 3;",
    );
    run(&timing, usize::MAX, CaseCategory::Illegal);
    let short = THUNDER
        .replace("colorless: 8", "colorless: 3")
        .replace("red: 2", "red: 1");
    run(
        &actions(&short, "A activate $unearth_leaves ability printed 3;"),
        usize::MAX,
        CaseCategory::Illegal,
    );
    for source in [
        THUNDER.replace("zone = A.graveyard", "zone = A.hand"),
        THUNDER.replace("zone = A.graveyard", "zone = battlefield"),
        THUNDER.replace(
            "owner = A; controller = A; zone = A.graveyard;",
            "owner = B; controller = B; zone = B.graveyard;",
        ),
        THUNDER.replace("colorless: 8, red: 2", "colorless: 10"),
    ] {
        run(
            &actions(&source, "A activate $unearth_leaves ability printed 3;"),
            usize::MAX,
            CaseCategory::Illegal,
        );
    }
    run(
        &actions(
            THUNDER,
            "A activate $unearth_leaves ability printed 3 hold; \
             A activate $unearth_end ability printed 3;",
        ),
        usize::MAX,
        CaseCategory::Illegal,
    );
    let bounce = THUNDER.replace("colorless: 8, red: 2", "colorless: 8, red: 2, blue: 2");
    facts(
        &run(
            &actions(
                &bounce,
                r#"A activate $unearth_leaves ability printed 3;
                 A cast "Unsummon" as $bounce_unearth targeting $unearth_leaves;
                 A cast "Unsummon" as $bounce_normal targeting $normal;"#,
            ),
            usize::MAX,
            CaseCategory::Legal,
        ),
        &["$unearth_leaves.zone = exile;", "$normal.zone = A.hand;"],
    );
}
