//! Recipient impact: new Historic target predicate and attached-controller attack
//! restriction in the catalog, plus existing attachment, draw, characteristic
//! count and granted-trigger shapes. Paired foundations below check initial
//! views, casting, departure, trigger placement and resolution for both players.
//! Publication admission remains unverified without the unified checkout report.

macro_rules! case {
    ($name:literal) => {
        (
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".mtg"
            )),
            include_str!(concat!(
                "../../../compliance/cases/foundation/05-effects/",
                $name,
                ".check"
            )),
        )
    };
}

fn paired(cases: &[(&str, &str)]) {
    let sources = cases.iter().map(|(s, _)| s.as_bytes()).collect::<Vec<_>>();
    let mut run = crate::adapter::fixture_session_for_sources(&sources).expect("fixture session");
    for (source, expected) in cases {
        let illegal = expected.starts_with("illegal;");
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = run(source.as_bytes(), "aura-draw-foundation", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(
                result.code,
                u8::from(illegal),
                "{path:?}: {output}\n{source}"
            );
            for fact in expected.lines().filter(|line| !line.is_empty() && !illegal) {
                assert!(
                    output.lines().any(|line| line == fact),
                    "{path:?}: missing {fact}\n{output}"
                );
            }
            if illegal {
                let diagnostic = if source.contains("attached-hexproof-rejects-opponent")
                    || source.contains("attached_hexproof_rejects_opponent")
                {
                    "illegal_target_decision"
                } else if source.contains("attached_flying_rejects_ground_blocker") {
                    "illegal_blocker"
                } else {
                    "illegal_attacker"
                };
                assert_eq!(output.trim(), diagnostic, "{path:?}: {source}");
            }
        }
    }
}

pub(crate) fn generic_aura_draw_overlay_has_complete_rules_text() {
    paired(&[
        case!("attached-historic-draw"),
        case!("attached-controller-attack-draw"),
        case!("attached-pump-flying-attack-draw"),
        case!("attached-controller-hand-draw"),
    ]);
}

pub(crate) fn historic_uses_each_type_and_ignores_the_aura_departure() {
    paired(&[
        case!("attached-legendary-departure-draw"),
        case!("attached-saga-departure-draw"),
        case!("attached-hexproof-rejects-opponent"),
        case!("attached-historic-source-leaves"),
    ]);
}

pub(crate) fn attached_attack_requirement_preserves_ability_and_controller_scope() {
    paired(&[
        case!("attached-attack-rejects-omission"),
        case!("attached-attack-allows-unable"),
        case!("attached-attack-allows-own-controller"),
        case!("attached-attack-preserves-intrinsic-requirement"),
        case!("attached-attack-source-leaves"),
        case!("attached-death-draw-ignores-bounce"),
    ]);
}

pub(crate) fn granted_flying_and_draw_end_with_the_aura_and_hand_count_follows_control() {
    paired(&[
        case!("attached-flying-rejects-ground-blocker"),
        case!("attached-pump-grant-source-leaves"),
        case!("attached-hand-count-follows-controller"),
    ]);
}

pub(crate) fn distinct_attack_grants_stack_and_draw_for_the_host_controller() {
    paired(&[
        case!("attached-attack-grants-stack"),
        case!("attached-attack-draw-follows-host-controller"),
    ]);
}
