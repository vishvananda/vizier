//! Recipient review on base 2aa23c5222a85ecfd2b9bfa6d982b5dd4b1bf0e1:
//! these cards compose supported typed activations without new representation,
//! visibility, cost/action vocabulary or continuation shapes. Shared owners are
//! vizier-rules contracts, vizier-magic mana, continuous effects, regeneration and
//! combat, and vizier-compliance's `execute::player_view` issued-action boundary.
//! Positive/negative foundation proof includes `foundation.mana.snow_source_pays_snow_cost` /
//! `foundation.mana.ordinary_source_rejects_snow_cost`,
//! `foundation.combat.snow_landwalk_allows_ordinary_land_blocker` /
//! `foundation.combat.snow_landwalk_rejects_colorless_reach_blocker`, and
//! `foundation.rebel-search.inclusive-3` / `foundation.rebel-search.nonpermanent`.
//! The eight set cases and controls below exercise initial views, payment,
//! library choices, resolution, zone changes and cleanup through both recipients.
//! Unified integration admission remains unverified.
use crate::ExecutionPath;

const CENTAUR: &str = include_str!("testdata/snow-boreal-original.mtg");
const IRONFOOT: &str = include_str!("testdata/phyrexian-ironfoot-probe.mtg");
const DEAD: &str = include_str!("testdata/rimebound-dead-activation-review.mtg");
const MUSHER: &str = include_str!("testdata/zombie-musher-activation-review.mtg");
const YETI: &str = include_str!("testdata/frostpeak-yeti-probe.mtg");
const DRAUGR: &str = include_str!("testdata/grim-draugr-probe.mtg");
const PILLAR: &str = include_str!("testdata/icebind-pillar-probe.mtg");
const SPEAKER: &str = include_str!("testdata/blightspeaker-probe.mtg");

fn actions(source: &str, actions: &str) -> String {
    let (setup, _) = source.split_once("actions {").unwrap();
    format!("{setup}actions {{ {actions} }}")
}

fn check_variants(variants: &[(String, u8, &[&str])]) {
    let sources = variants
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (index, (source, code, facts)) in variants.iter().enumerate() {
        let mut native = None;
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(source.as_bytes(), "snow-activation-review", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, *code, "variant {index}, {path:?}: {output}");
            for fact in *facts {
                assert!(
                    output.lines().any(|line| line == *fact),
                    "variant {index}, {path:?}: missing {fact}: {output}"
                );
            }
            if *code == 0 {
                if let Some(native) = &native {
                    assert_eq!(
                        &result.output, native,
                        "variant {index}: recipient observation"
                    );
                } else {
                    native = Some(result.output);
                }
            }
        }
    }
}

pub(crate) fn canonical_cards_agree_through_both_recipients() {
    check_variants(&[
        (CENTAUR.into(), 1, &[]),
        (MUSHER.into(), 1, &[]),
        (YETI.into(), 1, &[]),
        (DRAUGR.into(), 1, &[]),
        (
            IRONFOOT.into(),
            0,
            &[
                "$ironfoot.tapped = true;",
                "$activated_ironfoot.tapped = false;",
            ],
        ),
        (
            DEAD.into(),
            0,
            &[
                "$skeleton.zone = battlefield;",
                "$skeleton.tapped = true;",
                "$skeleton.damage = 0;",
            ],
        ),
        (
            PILLAR.into(),
            0,
            &["$artifact.tapped = true;", "$creature.tapped = true;"],
        ),
        (
            SPEAKER.into(),
            0,
            &["A.life = 20;", "B.life = 19;", "$rebel.zone = battlefield;"],
        ),
    ]);
}

pub(crate) fn successful_effects_and_blocking_controls_are_observed() {
    check_variants(&[
        (
            actions(CENTAUR, "A activate $centaur ability printed 1;"),
            0,
            &[
                "$centaur.power = 3;",
                "$centaur.toughness = 3;",
                "stack.objects = [];",
            ],
        ),
        (
            actions(
                MUSHER,
                "A activate $musher ability printed 2; A cast @destroy_creature as $destroy targeting $musher;",
            ),
            0,
            &[
                "$musher.zone = battlefield;",
                "$musher.tapped = true;",
                "$musher.damage = 0;",
            ],
        ),
        (
            actions(DRAUGR, "A activate $draugr ability printed 1;"),
            0,
            &[
                "$draugr.power = 4;",
                "$draugr.toughness = 2;",
                "$snow_forest.tapped = true;",
            ],
        ),
        // With no temporary grant a single ordinary blocker is legal.
        (
            actions(
                YETI,
                "A attack [$yeti] at B hold; B block [$blocker -> $yeti];",
            ),
            0,
            &[],
        ),
        (
            actions(
                DRAUGR,
                "A attack [$draugr] at B hold; B block [$blocker -> $draugr];",
            ),
            0,
            &[],
        ),
        // Landwalk cares about the defending player's snow land, not our own.
        (
            MUSHER.replace(
                "supertypes = [basic, snow];\n    types = [land];\n  }",
                "supertypes = [basic];\n    types = [land];\n  }",
            ),
            0,
            &["$musher.zone = battlefield;", "$musher.tapped = true;"],
        ),
    ]);
}

pub(crate) fn regeneration_shields_are_consumed_and_can_be_activated_while_tapped() {
    let dead = DEAD.replace(
        "state {",
        "state { card @snow_land as $extra { owner = A; controller = A; zone = battlefield; }",
    );
    let once = "A activate $skeleton ability printed 1; A cast @destroy_creature as $first targeting $skeleton;";
    let twice = format!(
        "{once} A activate $skeleton ability printed 1; A cast @destroy_creature as $second targeting $skeleton;"
    );
    check_variants(&[
        (
            actions(
                &dead,
                &format!("{once} A cast @destroy_creature as $second targeting $skeleton;"),
            ),
            0,
            &["$skeleton.zone = A.graveyard;"],
        ),
        (
            actions(&dead, &twice),
            0,
            &[
                "$skeleton.zone = battlefield;",
                "$skeleton.tapped = true;",
                "$skeleton.damage = 0;",
            ],
        ),
        (
            actions(
                &dead,
                &format!("{twice} A cast @destroy_creature as $third targeting $skeleton;"),
            ),
            0,
            &["$skeleton.zone = A.graveyard;"],
        ),
    ]);
}

pub(crate) fn draugr_stacks_and_menace_allows_two_blockers() {
    // Both payments have enough snow mana regardless of which lands pay first.
    let draugr = DRAUGR
        .replace(
            "card \"Balduvian Bears\" as $blocker",
            "card \"Wall of Stone\" as $blocker",
        )
        .replace("state {", "state {\n  card \"Snow-Covered Forest\" as $extra { owner = A; controller = A; zone = battlefield; }\n  card \"Snow-Covered Forest\" as $third_snow { owner = A; controller = A; zone = battlefield; }\n  card \"Snow-Covered Forest\" as $fourth_snow { owner = A; controller = A; zone = battlefield; }\n  card \"Wall of Stone\" as $second { owner = B; controller = B; zone = battlefield; }")
        .replace("mana A = { green: 1 };", "");
    check_variants(&[(
        actions(
            &draugr,
            "A activate $draugr ability printed 1; A activate $draugr ability printed 1; A attack [$draugr] at B hold; B block [$blocker -> $draugr, $second -> $draugr];",
        ),
        0,
        &[
            "$draugr.power = 5;",
            "$draugr.toughness = 2;",
            "$draugr.zone = battlefield;",
            "$blocker.zone = battlefield;",
            "$second.zone = battlefield;",
            "$snow_forest.tapped = true;",
            "$extra.tapped = true;",
            "$third_snow.tapped = true;",
            "$fourth_snow.tapped = true;",
            "B.life = 20;",
        ],
    )]);
}

pub(crate) fn snow_activations_refuse_ordinary_mana_and_invalid_targets() {
    let first_activations = [
        (CENTAUR, "A activate $centaur ability printed 1;"),
        (DEAD, "A activate $skeleton ability printed 1;"),
        (MUSHER, "A activate $musher ability printed 2;"),
        (YETI, "A activate $yeti ability printed 1;"),
        (DRAUGR, "A activate $draugr ability printed 1;"),
        (
            PILLAR,
            "A activate $pillar_1 ability printed 1 targeting $artifact;",
        ),
        (
            IRONFOOT,
            "B pass priority; A pass priority; B pass priority; A pass priority; A activate $activated_ironfoot ability printed 2;",
        ),
    ];
    let mut variants = first_activations
        .into_iter()
        .map(|(source, sequence)| {
            (
                actions(source, sequence)
                    .replace("[basic, snow]", "[basic]")
                    .replace("\"Snow-Covered ", "\""),
                1,
                &[][..],
            )
        })
        .collect::<Vec<_>>();
    variants.push((
        actions(
            PILLAR,
            "A activate $pillar_1 ability printed 1 targeting $snow_forest_1;",
        ),
        1,
        &[],
    ));
    variants.push((actions(PILLAR, "A activate $pillar_1 ability printed 1 targeting $artifact; A activate $pillar_1 ability printed 1 targeting $creature;"), 1, &[]));
    check_variants(&variants);
}

fn at_end_step(source: &str) -> String {
    source.replacen("state {", "state {\n  turn { number = 2; active = A; phase = ending; step = end; upcoming = [B, A]; }\n  priority { holder = A; started_with = A; passed = []; }", 1)
}

pub(crate) fn temporary_grants_expire_and_centaur_resets_on_opponents_turn() {
    let centaur = at_end_step(CENTAUR);
    let next_combat = |source: &str| {
        at_end_step(source)
            .replace("upcoming = [B, A]", "upcoming = [A, B]")
            .replace(
                "state {",
                "state { card \"Island\" as $draw { owner = A; zone = A.library; }",
            )
    };
    // Keep the subject alive: printed graveyard stats would hide a stale pump.
    // The old local 2/2 blocker is now a printed card, so substitute a real
    // zero-power blocker rather than mutating a definition that is absent.
    let blocker = "card \"Balduvian Bears\" as $blocker";
    assert!(DRAUGR.contains(blocker), "printed Draugr blocker anchor");
    let draugr = next_combat(DRAUGR).replace(blocker, "card \"Aegis Turtle\" as $blocker");
    let yeti = next_combat(YETI);
    check_variants(&[
        (
            actions(
                &centaur,
                "A activate $centaur ability printed 1; A pass priority; B pass priority;",
            ),
            0,
            &[
                "$centaur.power = 2;",
                "$centaur.toughness = 2;",
                "turn.active_player = B;",
            ],
        ),
        (
            actions(
                &centaur,
                "A activate $centaur ability printed 1; A pass priority; B pass priority; B pass priority; A activate $centaur ability printed 1;",
            ),
            0,
            &[
                "$centaur.power = 3;",
                "$centaur.toughness = 3;",
                "turn.active_player = B;",
            ],
        ),
        // Prove the snow payment and pump before the cleanup endpoint.
        (
            actions(&draugr, "A activate $draugr ability printed 1;"),
            0,
            &[
                "$draugr.power = 4;",
                "$draugr.toughness = 2;",
                "$snow_forest.tapped = true;",
            ],
        ),
        (
            actions(
                &draugr,
                "A activate $draugr ability printed 1; A pass priority; B pass priority; A attack [$draugr] at B hold; B block [$blocker -> $draugr];",
            ),
            0,
            &[
                "$draugr.zone = battlefield;",
                "$draugr.power = 3;",
                "$draugr.toughness = 2;",
            ],
        ),
        (
            actions(
                &yeti,
                "A activate $yeti ability printed 1; A pass priority; B pass priority; A attack [$yeti] at B hold; B block [$blocker -> $yeti];",
            ),
            0,
            &[],
        ),
    ]);
}
