//! Recipient impact: these cards compose existing draw/discard decisions,
//! controlled spell copies, captured blocking restrictions, counter costs and
//! prevention shields. No new representation or recipient mapping is added.
//! Shared owners are the rules IR, engine costs/counters/prevention, and Magic's
//! copy, combat and duration hooks. The eight canonical set cases below and
//! their positive/negative mutations cover payment, suspension, zone change,
//! resolution and cleanup. Unified `PlayerView` admission remains unverified.

use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, observe,
    parse_input, serialize_observation,
};

use vizier_protocol::vizier::test::compliance::v1::ActionResult;

const NIVIX: &str = include_str!("testdata/rtr-nivix-guildmage-original.mtg");
const PATHFINDER: &str = include_str!("testdata/kozilek-s-pathfinder-probe.mtg");
// Mutation probes below require the original synthetic mana and damage helpers.
const DRUID: &str = include_str!("testdata/devoted-druid-private-mutations.mtg");
const VERGE: &str = include_str!("testdata/sandstorm-verge-activation-original.mtg");
const MEDIC: &str = include_str!("testdata/barrenton-medic-private-mutations.mtg");
const WRETCH: &str = include_str!("testdata/cinderhaze-wretch-probe.mtg");
const GEIST: &str = include_str!("../../../compliance/cases/sets/SOI/geistblast.mtg");
const SHINEN: &str = include_str!("testdata/shinen-of-fear-s-chill-probe.mtg");

fn actions(source: &str, actions: &str) -> String {
    format!(
        "{}actions {{ {actions} }}",
        source.split_once("actions {").unwrap().0
    )
}

fn session() -> impl FnMut(&str, bool, &[&str]) {
    let compiler = CasePackCompiler::for_named_cards(&[
        "Nivix Guildmage",
        "Kozilek's Pathfinder",
        "Devoted Druid",
        "Sandstorm Verge",
        "Barrenton Medic",
        "Cinderhaze Wretch",
        "Geistblast",
        "Gut Shot",
        "Seal of Fire",
        "Shinen of Fear's Chill",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Wastes",
    ])
    .unwrap();
    let mut packs = std::collections::BTreeMap::new();
    move |source, legal, facts| {
        let parsed = parse_input(source, "activated-corpus-review").unwrap();
        let pack = packs
            .entry(crate::CasePackCompiler::fixture_key(&parsed))
            .or_insert_with(|| compiler.compile_fixture(&parsed).unwrap())
            .clone();
        let input = elaborate_input(parsed, &pack).unwrap();
        let fixture = build_fixture(&input, pack).unwrap();
        let result = execute_fixture(fixture, &input).unwrap();
        assert_eq!(
            result.report.outcomes.len(),
            input.actions.len(),
            "{source}\n{:?}",
            result.report
        );
        let prefix = if legal {
            input.actions.len()
        } else {
            input.actions.len() - 1
        };
        assert!(
            result.report.outcomes[..prefix]
                .iter()
                .all(|outcome| matches!(
                    outcome.result(),
                    ActionResult::Committed | ActionResult::Suspended
                )),
            "setup failed: {source}\n{:?}",
            result.report
        );
        assert_eq!(
            result.report.category,
            if legal {
                CaseCategory::Legal
            } else {
                CaseCategory::Illegal
            },
            "{source}\n{:?}",
            result.report
        );
        if legal {
            assert!(result.report.replay_checked);
            let output = serialize_observation(&observe(&result, &input).unwrap()).unwrap();
            for fact in facts {
                assert!(
                    output.lines().any(|line| line == *fact),
                    "missing {fact}: {output}"
                );
            }
        }
    }
}

pub(crate) fn copies_enforce_controller_type_zone_cost_and_optional_targets() {
    let mut run = session();
    run(
        NIVIX,
        true,
        &[
            "$drawn.zone = A.graveyard;",
            "$discard.zone = A.hand;",
            "A.life = 18;",
            "B.life = 18;",
        ],
    );
    run(
        &NIVIX.replace("choice 0 = A;", "choice 0 = [];"),
        true,
        &["A.life = 20;", "B.life = 16;"],
    );
    // The controller can discard the freshly drawn card, and can activate
    // without tapping even when the creature is new or already tapped.
    run(
        &NIVIX.replace("controlled_since = before_current_turn;", "tapped = true;"),
        true,
        &["$guildmage.tapped = true;"],
    );
    run(
        &actions(
            &NIVIX.replace("blue: 2", "blue: 0"),
            "A activate $guildmage ability printed 1;",
        ),
        false,
        &[],
    );
    // Isolate each invalid activation so no earlier failure can satisfy it.
    for (source, name, ability) in [(NIVIX, "$guildmage", 2), (GEIST, "$geistblast", 2)] {
        let geistblast = name == "$geistblast";
        let source = if geistblast {
            source
                .replace("zone = A.hand;", "zone = A.graveyard;")
                .replace("state {", "state { mana B = { red: 1 };")
        } else {
            source.into()
        };
        let spell = if geistblast {
            r#""Gut Shot""#
        } else {
            "@blast"
        };
        let valid = format!(
            "A cast {spell} as $original targeting B hold; A activate {name} ability printed {ability} targeting $original hold;"
        );
        run(&actions(&source, &valid), true, &[]);
        // Permanent spells and opposing instants are both excluded.
        let permanent = source
            .replace("types = [instant];", "types = [enchantment];")
            .replace("abilities { spell deal_damage target 2; }", "");
        run(
            &actions(
                &permanent,
                &valid
                    .replace("Gut Shot", "Seal of Fire")
                    .replace("targeting B hold;", "hold;"),
            ),
            false,
            &[],
        );
        let opposing = format!(
            "A pass priority; B cast {spell} as $original targeting A hold; B pass priority; A activate {name} ability printed {ability} targeting $original hold;"
        );
        run(&actions(&source, &opposing), false, &[]);
    }
    run(
        GEIST,
        true,
        &["$geistblast.zone = exile;", "A.life = 19;", "B.life = 17;"],
    );
    run(
        &GEIST.replace("choice 0 = A;", "choice 0 = [];"),
        true,
        &["A.life = 20;", "B.life = 16;"],
    );
    let activate = r#"A cast "Gut Shot" as $original targeting B hold; A activate $geistblast ability printed 2 targeting $original hold;"#;
    run(&actions(GEIST, activate), false, &[]);
    let grave = GEIST.replace("zone = A.hand;", "zone = A.graveyard;");
    run(
        &actions(&grave, activate),
        true,
        &["$geistblast.zone = exile;", "$original.zone = stack;"],
    );
    run(
        &actions(&grave.replace("blue: 1", "blue: 0"), activate),
        false,
        &[],
    );
    // Reusing the exiled source is refused even before the first copy resolves.
    run(
        &actions(
            &grave,
            &format!(
                "{activate} A activate $geistblast ability printed 2 targeting $original hold;"
            ),
        ),
        false,
        &[],
    );
    // Sorceries are also copyable; the resolution still offers a new target.
    run(
        &NIVIX.replace("types = [instant];", "types = [sorcery];"),
        true,
        &["A.life = 18;", "B.life = 18;"],
    );
}

pub(crate) fn blocking_restrictions_have_exact_scope_payment_timing_and_duration() {
    let mut run = session();
    run(PATHFINDER, false, &[]);
    let prefix = "A activate $pathfinder ability printed 1 targeting $blocker;";
    run(
        &actions(PATHFINDER, prefix),
        true,
        &["$pathfinder.tapped = false;"],
    );
    run(
        &actions(&PATHFINDER.replace("colorless: 1", "red: 1"), prefix),
        false,
        &[],
    );
    // The chosen blocker remains able to block a different attacker.
    let other = PATHFINDER.replace("card \"Balduvian Bears\" as $blocker", "card \"Balduvian Bears\" as $other { owner = A; controller = A; zone = battlefield; controlled_since = before_current_turn; }\n  card \"Balduvian Bears\" as $blocker");
    run(
        &actions(
            &other,
            &format!(
                "{prefix} A attack [$pathfinder, $other] at B hold; B block [$blocker -> $other];"
            ),
        ),
        true,
        &["B.life = 15;"],
    );
    let draws = PATHFINDER.replace("state {", "state {\n card \"Island\" as $adraw { owner = A; zone = library; }\n card \"Island\" as $bdraw { owner = B; zone = library; }");
    run(
        &actions(
            &draws,
            &format!(
                "{prefix} A attack [] at B; B attack [] at A; A attack [$pathfinder] at B hold; B block [$blocker -> $pathfinder];"
            ),
        ),
        true,
        &["B.life = 20;", "turn.number = 4;"],
    );

    run(VERGE, false, &[]);
    let prefix = "A activate $mana_source ability printed 1; A cast @payment as $payment targeting B; A activate $block_source ability printed 2 targeting $blocker;";
    run(
        &actions(VERGE, prefix),
        true,
        &[
            "B.life = 19;",
            "$mana_source.tapped = true;",
            "$block_source.tapped = true;",
        ],
    );
    for source in [
        VERGE.replace("active = A", "active = B"),
        VERGE.replace("colorless: 3", "colorless: 2"),
    ] {
        run(&actions(&source, prefix), false, &[]);
    }
    let combat = VERGE.replace("state {", "state { card \"Wastes\" as $one { owner = A; controller = A; zone = battlefield; } card \"Wastes\" as $two { owner = A; controller = A; zone = battlefield; } card \"Wastes\" as $three { owner = A; controller = A; zone = battlefield; }");
    run(
        &actions(
            &combat,
            "A attack [] at B hold; A activate $one ability printed 1; A activate $two ability printed 1; A activate $three ability printed 1; A activate $block_source ability printed 2 targeting $blocker;",
        ),
        false,
        &[],
    );
    let on_stack = "A cast @payment as $spell targeting B hold; A activate $block_source ability printed 2 targeting $blocker;";
    run(
        &actions(&VERGE.replace("colorless: 3", "colorless: 4"), on_stack),
        false,
        &[],
    );
    let draws = VERGE.replace("state {", "state {\n card @blocker as $adraw { owner = A; zone = library; }\n card @blocker as $bdraw { owner = B; zone = library; }");
    run(
        &actions(
            &draws,
            &format!(
                "{prefix} A attack [] at B; B attack [] at A; A attack [$attacker] at B hold; B block [$blocker -> $attacker];"
            ),
        ),
        true,
        &["B.life = 19;"],
    );
}

pub(crate) fn counter_costs_are_immediate_repeatable_and_can_kill_the_source() {
    let mut run = session();
    run(
        DRUID,
        true,
        &["$druid.toughness = 1;", "$payment.zone = A.graveyard;"],
    );
    let once = "A activate $druid ability printed 1; A activate $druid ability printed 2 hold;";
    run(
        &actions(DRUID, once),
        true,
        &[
            "$druid.tapped = true;",
            "$druid.toughness = 1;",
            "$druid.counter[\"-1/-1\"] = 1;",
        ],
    );
    let twice = "A activate $druid ability printed 1; A activate $druid ability printed 2; A activate $druid ability printed 1; A cast @green_spell as $first targeting B; A cast @green_spell as $second targeting B; A activate $druid ability printed 2;";
    run(
        &actions(DRUID, twice),
        true,
        &["$druid.zone = A.graveyard;", "B.life = 18;"],
    );
    let new_druid = DRUID
        .replace("zone = battlefield;", "zone = A.hand;")
        .replace("green: 0", "green: 1")
        .replace("colorless: 0", "colorless: 1");
    run(
        &actions(
            &new_druid,
            "A cast $druid as $new; A activate $druid ability printed 1;",
        ),
        false,
        &[],
    );
    run(
        &actions(
            DRUID,
            "A activate $druid ability printed 1; A activate $druid ability printed 1;",
        ),
        false,
        &[],
    );
    run(
        WRETCH,
        true,
        &["$discarded.zone = B.graveyard;", "$wretch.toughness = 1;"],
    );
    run(
        &actions(
            &WRETCH.replace("active = A", "active = B"),
            "A activate $wretch ability printed 1 targeting B;",
        ),
        false,
        &[],
    );
    let combat = WRETCH.replace("phase = postcombat_main", "phase = precombat_main");
    run(
        &actions(
            &combat,
            "A attack [] at B hold; A activate $wretch ability printed 1 targeting B; B choose for $wretch choice 0 = $discarded;",
        ),
        true,
        &["$discarded.zone = B.graveyard;"],
    );
    let repeated = "A activate $wretch ability printed 1 targeting B; B choose for $wretch choice 0 = $discarded; A activate $wretch ability printed 2; A activate $wretch ability printed 1 targeting B; A activate $wretch ability printed 2;";
    run(
        &actions(WRETCH, repeated),
        true,
        &["$wretch.zone = A.graveyard;"],
    );
    run(
        &actions(
            &WRETCH.replace("active = A", "active = B"),
            "A activate $wretch ability printed 2;",
        ),
        true,
        &["$wretch.toughness = 1;"],
    );
}

pub(crate) fn prevention_and_channel_cover_consumption_expiry_and_source_zones() {
    let mut run = session();
    run(MEDIC, true, &["B.life = 19;", "$medic.toughness = 3;"]);
    let shield = "A activate $medic ability printed 1 targeting B;";
    run(
        &actions(
            MEDIC,
            &format!(
                "{shield} A cast @blast as $one targeting B; A cast @blast as $two targeting B;"
            ),
        ),
        true,
        &["B.life = 17;"],
    );
    let draws = MEDIC
        .replace("phase = postcombat_main", "phase = precombat_main")
        .replace(
            "state {",
            "state {\n card @blast as $draw { owner = B; zone = library; }",
        );
    run(
        &actions(
            &draws,
            &format!(
                "{shield} A attack [] at B; B attack [] at A; B cast @blast as $blast targeting B;"
            ),
        ),
        true,
        &["B.life = 18;"],
    );
    // The same shield targets creatures and planeswalkers, not only players.
    for (definition, fact) in [
        (
            "types = [creature]; power = 0; toughness = 5;",
            "$victim.damage = 1;",
        ),
        (
            "types = [planeswalker]; loyalty = 5;",
            "$victim.counter[\"loyalty\"] = 4;",
        ),
    ] {
        let source = MEDIC.replace("definitions {", &format!("definitions {{ card @victim {{ name = \"Shield Victim\"; {definition} }}")).replace("state {", "state { card @victim as $victim { owner = B; controller = B; zone = battlefield; }");
        run(
            &actions(
                &source,
                "A activate $medic ability printed 1 targeting $victim; A cast @blast as $blast targeting $victim;",
            ),
            true,
            &[fact],
        );
    }
    run(&actions(MEDIC, &format!("{shield} {shield}")), false, &[]);
    run(SHINEN, false, &[]);
    let channel = "A activate $channel_shinen ability printed 2 targeting $blocker hold;";
    run(
        &actions(SHINEN, channel),
        true,
        &[
            "$channel_shinen.zone = A.graveyard;",
            "$blocker.zone = battlefield;",
        ],
    );
    run(
        &actions(&SHINEN.replace("black: 1", "black: 0"), channel),
        false,
        &[],
    );
    run(
        &actions(
            SHINEN,
            "A activate $intrinsic_shinen ability printed 2 targeting $blocker;",
        ),
        false,
        &[],
    );
    run(
        &actions(
            &SHINEN.replace("owner = A; zone = A.hand;", "owner = B; zone = B.hand;"),
            channel,
        ),
        false,
        &[],
    );
    let attacker = "as $attacker { owner = A; controller = A;";
    assert!(SHINEN.contains(attacker));
    let opponent = SHINEN
        .replace("active = A", "active = B")
        .replace(attacker, "as $attacker { owner = B; controller = B;");
    run(
        &actions(
            &opponent,
            "A pass priority; B attack [$attacker] at A hold; A block [$intrinsic_shinen -> $attacker];",
        ),
        false,
        &[],
    );
    run(
        &actions(
            &opponent,
            "A activate $channel_shinen ability printed 2 targeting $blocker;",
        ),
        true,
        &["$channel_shinen.zone = A.graveyard;"],
    );
    let draws = SHINEN.replace(
        "state {",
        concat!(
            "state {\n",
            " card \"Forest\" as $adraw { owner = A; zone = library; }\n",
            " card \"Forest\" as $bdraw { owner = B; zone = library; }",
        ),
    );
    run(
        &actions(
            &draws,
            "A activate $channel_shinen ability printed 2 targeting $blocker; A attack [] at B; B attack [] at A; A attack [$attacker] at B hold; B block [$blocker -> $attacker];",
        ),
        true,
        &["B.life = 20;"],
    );
}
