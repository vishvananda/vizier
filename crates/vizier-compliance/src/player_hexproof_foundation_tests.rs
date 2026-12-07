//! Player hexproof is a Magic static restriction queried at target validation.
//! Sources use ordinary public characteristics; no new wire state is introduced.
//! Paired execution round-trips both recipients and checks independent roots at
//! setup, issued actions, resolutions and zone changes. Integration admission
//! beyond this isolated checkout remains unverified.
use crate::ExecutionPath;

type Case = (&'static str, &'static str);
macro_rules! case {
    ($path:literal) => {
        (
            include_str!(concat!("../../../compliance/cases/", $path, ".mtg")),
            include_str!(concat!("../../../compliance/cases/", $path, ".check")),
        )
    };
}
const FOUNDATION: &[Case] = &[
    case!("foundation/player-hexproof/opponent-spell"),
    case!("foundation/player-hexproof/opponent-ability"),
    case!("foundation/player-hexproof/friendly-and-untargeted"),
    case!("foundation/player-hexproof/creature-keyword-near-miss"),
    case!("foundation/player-hexproof/inactive-in-hand"),
    case!("foundation/player-hexproof/source-leaves"),
    case!("foundation/player-hexproof/resolution-recheck"),
    case!("foundation/player-hexproof/ability-removal"),
];
const EXEMPLARS: &[Case] = &[
    case!("sets/JOU/aegis-of-the-gods"),
    case!("sets/EVE/spirit-of-the-hearth"),
    case!("sets/WAR/teyo-the-shieldmage"),
    case!("sets/M11/leyline-of-sanctity"),
];

fn oracle() -> Vec<vizier_content_magic::CardSource> {
    include_str!("../../../fixtures/cards/player-hexproof-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn run(cases: &[Case], reject_opposing_target: bool) {
    let sources = cases
        .iter()
        .map(|(source, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute =
        crate::adapter::fixture_session_for_sources_with_oracle(&sources, &oracle()).unwrap();
    for (source, expected) in cases {
        let code = u8::from(expected.starts_with("illegal;"));
        let mut observations = Vec::new();
        for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
            let result = execute(source.as_bytes(), "player-hexproof.mtg", path);
            assert_eq!(
                result.code,
                code,
                "{path:?}: {source}\n{}",
                String::from_utf8_lossy(&result.output)
            );
            if code == 0 {
                let observation = String::from_utf8(result.output).unwrap();
                for fact in expected.lines().filter(|line| line.contains(" = ")) {
                    assert!(
                        observation.lines().any(|line| line == fact),
                        "{path:?}: missing {fact}\n{observation}"
                    );
                }
                observations.push(observation);
            }
            if reject_opposing_target {
                let funded = source.replacen(
                    "state {",
                    "state {\n  card \"Forest\" as $opposing_mana { owner = B; controller = B; zone = battlefield; }",
                    1,
                );
                let prefix = funded.trim_end().strip_suffix('}').unwrap();
                let allowed = format!(
                    "{prefix}\nA pass priority;\nB activate $opposing_mana ability printed 1;\nB cast \"Hornet Sting\" as $opposing targeting B;\n}}\n"
                );
                let control = execute(allowed.as_bytes(), "player-hexproof-other-player.mtg", path);
                assert_eq!(
                    control.code,
                    0,
                    "{path:?}: {}",
                    String::from_utf8_lossy(&control.output)
                );
                let illegal = format!(
                    "{prefix}\nA pass priority;\nB activate $opposing_mana ability printed 1;\nB cast \"Hornet Sting\" as $opposing targeting A;\n}}\n"
                );
                let result = execute(illegal.as_bytes(), "player-hexproof-opposing.mtg", path);
                assert_eq!(
                    result.code,
                    1,
                    "{path:?}: {source}\n{}",
                    String::from_utf8_lossy(&result.output)
                );
            }
        }
        if code == 0 {
            assert_eq!(observations[0], observations[1], "{source}");
        }
    }
}

pub(crate) fn player_hexproof_targeting_foundations_cross_both_boundaries() {
    run(&FOUNDATION[..4], false);
}

pub(crate) fn player_hexproof_lifecycle_foundations_cross_both_boundaries() {
    run(&FOUNDATION[4..], false);
}

#[test]
fn hypothetical_flash_ward_revalidates_a_pending_player_target() {
    run(
        &[(
            include_str!("testdata/player-hexproof-entry-recheck-original.mtg"),
            include_str!("testdata/player-hexproof-entry-recheck-original.check"),
        )],
        false,
    );
}

#[test]
fn aegis_and_spirit_protect_players_through_both_boundaries() {
    run(&EXEMPLARS[..2], true);
}

pub(crate) fn teyo_and_leyline_protect_players_through_both_boundaries() {
    run(&EXEMPLARS[2..], true);
}

pub(crate) fn teyo_wall_defender_rejects_attack_even_with_haste() {
    let source = EXEMPLARS[2].0.replace(
        "state {",
        r#"state {
  turn { number = 2; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  card "Fervor" as $grant { owner = A; controller = A; zone = battlefield; }
  card "Balduvian Bears" as $hasty { owner = A; controller = A; zone = battlefield; controlled_since = 2; }"#,
    );
    let prefix = source.trim_end().strip_suffix('}').unwrap();
    let attack = format!("{prefix}\nA attack [$created_token_1] at B;\n}}\n");
    let allowed_attack = attack.replace("attack [$created_token_1]", "attack [$hasty]");
    let without_haste = allowed_attack.replace(
        "  card \"Fervor\" as $grant { owner = A; controller = A; zone = battlefield; }\n",
        "",
    );
    let mut execute =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source.as_bytes()], &oracle())
            .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let legal = execute(source.as_bytes(), "teyo-wall-ready.mtg", path);
        assert_eq!(legal.code, 0, "{}", String::from_utf8_lossy(&legal.output));
        let control = execute(allowed_attack.as_bytes(), "teyo-hasty-attacker.mtg", path);
        assert_eq!(
            control.code,
            0,
            "{}",
            String::from_utf8_lossy(&control.output)
        );
        let summoning_sick = execute(without_haste.as_bytes(), "teyo-no-haste.mtg", path);
        assert_eq!(
            summoning_sick.code,
            1,
            "{}",
            String::from_utf8_lossy(&summoning_sick.output)
        );
        let rejected = execute(attack.as_bytes(), "teyo-wall-defender.mtg", path);
        assert_eq!(
            rejected.code,
            1,
            "{}",
            String::from_utf8_lossy(&rejected.output)
        );
    }
}

pub(crate) fn leyline_opening_permission_can_be_declined() {
    let source = EXEMPLARS[3].0.replace("ordered [1]", "ordered []");
    let mut execute =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source.as_bytes()], &oracle())
            .unwrap();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let result = execute(source.as_bytes(), "leyline-declined.mtg", path);
        assert_eq!(
            result.code,
            0,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
        let observation = String::from_utf8(result.output).unwrap();
        assert!(
            observation
                .lines()
                .any(|line| line == "$subject.zone = A.hand;"),
            "{observation}"
        );
    }
}
