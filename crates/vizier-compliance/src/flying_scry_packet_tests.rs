//! Review: this packet composes existing flying, entry scry, Soulshift,
//! targeted tap and static library-top permission shapes. Shared owners are
//! `game/library_top_scry`, `game/projection_zones`, `game/query`, the trigger
//! compiler and the existing target/payment evaluators. The eight set cases
//! and the counterexamples below cover acceptance, refusal, optional choices,
//! suspended costs, private inspection and source departure. Foundation links
//! in each support shard cover the generic rules. Recipient admission remains
//! unverified on this lane; native projection and replay are not `PlayerView`
//! admission evidence.
//! Positive/negative foundation pairs include
//! `foundation.combat.flying_blocks_flying` / `flying_rejects_ground_blocker`,
//! `foundation.effects.entry_scry_two_order` / `entry_scry_unrelated_entry`,
//! `foundation.effects.soulshift_inclusive` / `soulshift_rejects_too_large`,
//! `foundation.effects.activated_taps_target` / `activated_tap_source_tapped`,
//! `foundation.effects.library_top_look` / `library_top_look_near_miss`, and
//! `foundation.effects.shroud_untargeted` / `shroud_friendly_spell`.
//! The effect case names after each slash share the prefix before it.

use crate::{
    CaseCategory, CasePackCompiler, ExecutedFixture, build_fixture, elaborate_input,
    execute_fixture, observe, parse_input, serialize_observation,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::{MagicEngine, ViewerProjection, state::ZoneKind};

const SCRY: [&str; 4] = [
    include_str!("testdata/willow-wind-probe.mtg"),
    include_str!("testdata/faerie-seer-probe.mtg"),
    include_str!("testdata/cloudreader-sphinx-probe.mtg"),
    include_str!("testdata/horizon-scholar-probe.mtg"),
];
const KAMI: [&str; 2] = [
    include_str!("testdata/soulshift-gibbering-kami.mtg"),
    include_str!("testdata/soulshift-hundred-talon-kami.mtg"),
];
const DRIFTER: &str = include_str!("testdata/squall-drifter-probe.mtg");
const SPHINX: &str = include_str!("testdata/sphinx-of-jwar-isle-probe.mtg");

fn compiler() -> &'static CasePackCompiler {
    static COMPILER: std::sync::OnceLock<CasePackCompiler> = std::sync::OnceLock::new();
    COMPILER.get_or_init(|| {
        CasePackCompiler::for_named_cards(&[
            "Willow-Wind",
            "Faerie Seer",
            "Cloudreader Sphinx",
            "Horizon Scholar",
            "Gibbering Kami",
            "Hundred-Talon Kami",
            "Squall Drifter",
            "Sphinx of Jwar Isle",
            "Reach Through Mists",
            "Murder",
            "Icy Manipulator",
            "Nevinyrral's Disk",
            "Urza's Bauble",
            "Ornithopter",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ])
        .unwrap()
    })
}

fn run(source: &str, actions: &str, category: CaseCategory) -> (ExecutedFixture, String) {
    let header = source.split_once("actions {").unwrap().0;
    let source = format!("{header}actions {{ {actions} }}");
    let parsed = parse_input(&source, "flying-scry-counterexample.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, category, "{:?}", result.report);
    assert_eq!(
        result.report.outcomes.len(),
        input.actions.len(),
        "{:?}",
        result.report
    );
    let output = if category == CaseCategory::Legal {
        assert!(result.report.replay_checked);
        serialize_observation(&observe(&result, &input).unwrap()).unwrap()
    } else {
        String::new()
    };
    (result, output)
}

fn reject_group_answer(source: &str, actions: &str) {
    let header = source.split_once("actions {").unwrap().0;
    let source = format!("{header}actions {{ {actions} }}");
    let parsed = parse_input(&source, "invalid-scry-answer.mtg").unwrap();
    let pack = compiler().compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let result = execute_fixture(build_fixture(&input, pack).unwrap(), &input).unwrap();
    assert_eq!(result.report.category, CaseCategory::Illegal);
    assert_eq!(
        result.report.diagnostic.as_deref(),
        Some("object-group answer is outside the pending choice")
    );
}

fn facts(output: &str, expected: &[&str]) {
    for fact in expected {
        assert!(
            output.lines().any(|line| line == *fact),
            "missing {fact}\n{output}"
        );
    }
}

fn visible(engine: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> Vec<ObjectId> {
    let mut projection = ViewerProjection::new(viewer, 1);
    engine
        .project_with(&mut projection)
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(owner))
        .unwrap()
        .cards
        .iter()
        .map(|card| projection.resolve(card.handle).unwrap())
        .collect()
}

pub(crate) fn scry_two_can_keep_split_or_bottom_and_rejects_uninspected_cards() {
    let resolve = "A cast $subject hold; A pass priority; B pass priority;
        A pass priority; B pass priority;";
    for source in SCRY {
        for (choices, order) in [
            (
                "ordered []; A choose for $subject choice 0 = ordered [$second, $first]",
                "A.library.objects = [$bottom, $third, $first, $second];",
            ),
            (
                "ordered [$second]",
                "A.library.objects = [$second, $bottom, $third, $first];",
            ),
            (
                "ordered [$second, $first]",
                "A.library.objects = [$second, $first, $bottom, $third];",
            ),
        ] {
            let (_, output) = run(
                source,
                &format!("{resolve} A choose for $subject choice 0 = {choices};"),
                CaseCategory::Legal,
            );
            facts(
                &output,
                &[order, "A.cards_drawn = 0;", "stack.objects = [];"],
            );
        }
        for choice in ["ordered [$third]", "ordered [$first, $first]"] {
            reject_group_answer(
                source,
                &format!("{resolve} A choose for $subject choice 0 = {choice};"),
            );
        }
        run(
            source,
            &format!("{resolve} B choose for $subject choice 0 = ordered [];"),
            CaseCategory::Illegal,
        );
        let unrelated = source.replace(
            "owner = A; zone = hand;",
            "owner = A; controller = A; zone = battlefield;",
        );
        let (_, output) = run(
            &unrelated,
            "A cast \"Ornithopter\" as $other;",
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                "A.library.objects = [$bottom, $third, $second, $first];",
                "stack.objects = [];",
            ],
        );
    }
}

pub(crate) fn soulshift_limits_type_owner_zone_and_optional_return() {
    let resolve = "A cast @destroy as $destroy targeting $kami;
        A choose for $kami choice 0 = $at_limit; A pass priority; B pass priority;";
    for source in KAMI {
        let (_, output) = run(
            source,
            &format!("{resolve} A cancel decision;"),
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                "$kami.zone = A.graveyard;",
                "$at_limit.zone = A.graveyard;",
                "stack.objects = [];",
            ],
        );
        run(
            source,
            "A cast @destroy as $destroy targeting $kami; A choose for $kami choice 0 = $above_limit;",
            CaseCategory::Illegal,
        );
        for replacement in [
            "owner = B; zone = B.graveyard;",
            "owner = A; zone = A.hand;",
        ] {
            let source =
                eligible_spirit(&source.replace("owner = A; zone = A.graveyard;", replacement));
            run(
                &source,
                "A cast @destroy as $destroy targeting $kami; A choose for $kami choice 0 = $at_limit;",
                CaseCategory::Illegal,
            );
        }
        let nonspirit =
            eligible_spirit(&source.replace("subtypes = [spirit]", "subtypes = [human]"));
        run(
            &nonspirit,
            "A cast @destroy as $destroy targeting $kami; A choose for $kami choice 0 = $at_limit;",
            CaseCategory::Illegal,
        );
        let exile = source.replace("Destroy target creature.", "Exile target creature.");
        let (_, output) = run(
            &exile,
            "A cast @destroy as $destroy targeting $kami;",
            CaseCategory::Legal,
        );
        facts(
            &output,
            &[
                "$kami.zone = exile;",
                "$at_limit.zone = A.graveyard;",
                "stack.objects = [];",
            ],
        );
    }
}

fn eligible_spirit(source: &str) -> String {
    source.replace("definitions {", "definitions { card @eligible { name = \"Generic Eligible Spirit\"; types = [creature]; subtypes = [spirit]; power = 1; toughness = 1; }")
        .replace("state {", "state { card @eligible as $eligible { owner = A; zone = A.graveyard; }")
}

pub(crate) fn squall_drifter_requires_white_untapped_ready_source_and_creature_target() {
    let activate = "A activate $drifter ability printed 2 targeting $target;";
    for source in [
        DRIFTER.replace("white: 1", "colorless: 1"),
        DRIFTER.replace(
            "controlled_since = before_current_turn;\n  }",
            "controlled_since = before_current_turn; tapped = true;\n  }",
        ),
        DRIFTER.replace(
            "card \"Sanctuary Cat\" as $target",
            "card \"Urza's Bauble\" as $target",
        ),
    ] {
        run(&source, activate, CaseCategory::Illegal);
    }
    let fresh = DRIFTER.replace("white: 1", "white: 2, colorless: 1")
        .replace("owner = A; controller = A; zone = battlefield;\n    controlled_since = before_current_turn;", "owner = A; zone = hand;");
    run(
        &fresh,
        &format!("A cast $drifter; {activate}"),
        CaseCategory::Illegal,
    );
    run(
        &DRIFTER.replace("white: 1", "white: 2"),
        &format!("{activate} {activate}"),
        CaseCategory::Illegal,
    );
    let (_, output) = run(
        DRIFTER,
        "A activate $drifter ability printed 2 creating $tap targeting $target hold;",
        CaseCategory::Legal,
    );
    facts(
        &output,
        &["$drifter.tapped = true;", "$target.tapped = false;"],
    );
    let (_, output) = run(
        &DRIFTER.replace("tapped = false", "tapped = true"),
        activate,
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$drifter.tapped = true;",
            "$target.tapped = true;",
            "stack.objects = [];",
        ],
    );
}

pub(crate) fn sphinx_shroud_refuses_both_players_spells_and_abilities() {
    for player in ["A", "B"] {
        let source = SPHINX
            .replace(
                "holder = A; started_with = B; passed = [B];",
                &format!("holder = {player}; started_with = B; passed = [];"),
            )
            .replace(
                "mana A = { blue: 1 };",
                "mana A = { black: 2, colorless: 1 };\n  mana B = { black: 2, colorless: 1 };",
            );
        run(
            &source,
            &format!("{player} cast \"Murder\" as $removal targeting $sphinx;"),
            CaseCategory::Illegal,
        );
        run(
            &source,
            &format!("{player} cast \"Murder\" as $removal targeting $flyer;"),
            CaseCategory::Legal,
        );
        let source = source.replace(
            "state {",
            &format!("state {{ card \"Icy Manipulator\" as $tap {{ owner = {player}; zone = battlefield; }}"),
        );
        run(
            &source,
            &format!("{player} activate $tap ability printed 1 targeting $sphinx;"),
            CaseCategory::Illegal,
        );
        run(
            &source,
            &format!("{player} activate $tap ability printed 1 targeting $flyer;"),
            CaseCategory::Legal,
        );
    }
}

pub(crate) fn sphinx_top_access_is_private_tracks_draw_and_expires_on_departure() {
    for (actions, expected) in [
        ("A pass priority;", "top"),
        ("A cast \"Reach Through Mists\" as $draw hold;", "top"),
        ("A cast \"Reach Through Mists\" as $draw;", "bottom"),
    ] {
        let (result, _) = run(SPHINX, actions, CaseCategory::Legal);
        let a = result.fixture.players["A"];
        let b = result.fixture.players["B"];
        let object = result.fixture.objects[expected];
        assert_eq!(visible(&result.fixture.engine, a, a), vec![object]);
        assert!(visible(&result.fixture.engine, b, a).is_empty());
        assert!(visible(&result.fixture.engine, a, b).is_empty());
    }
    let destroy_all = SPHINX.replace(
        "mana A = { blue: 1 };",
        "mana A = { blue: 1 };\n  card \"Nevinyrral's Disk\" as $sweep { owner = A; zone = battlefield; tapped = false; }",
    );
    let (result, output) = run(
        &destroy_all,
        "A activate $sweep ability printed 2;",
        CaseCategory::Legal,
    );
    facts(
        &output,
        &[
            "$sphinx.zone = A.graveyard;",
            "A.library.objects = [$bottom, $top];",
        ],
    );
    for viewer in ["A", "B"] {
        assert!(
            visible(
                &result.fixture.engine,
                result.fixture.players[viewer],
                result.fixture.players["A"]
            )
            .is_empty()
        );
    }
}
