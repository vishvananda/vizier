//! Recipient impact review at base 2aa23c5222a85ecfd2b9bfa6d982b5dd4b1bf0e1:
//! these eight set cases compose existing hybrid payment, activated mana,
//! sacrifice/draw and temporary continuous-effect owners without new shapes.
//! Positive set cases and the negative/cleanup variants below execute through
//! native and `PlayerView` paths, including their initial and continuation boundaries.
//! This is local paired proof; unified publication admission remains the integrator's.
const HOPPER: &str = include_str!("testdata/stream-hopper-probe.mtg");
const WEIRD: &str = include_str!("../../../compliance/cases/sets/RTR/frostburn-weird.mtg");
const LOCKETS: [(&str, &str); 6] = [
    (
        include_str!("../../../compliance/cases/sets/RNA/gruul-locket.mtg"),
        include_str!("../../../compliance/cases/sets/RNA/gruul-locket.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/GRN/boros-locket.mtg"),
        include_str!("../../../compliance/cases/sets/GRN/boros-locket.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/GRN/dimir-locket.mtg"),
        include_str!("../../../compliance/cases/sets/GRN/dimir-locket.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/GRN/izzet-locket.mtg"),
        include_str!("../../../compliance/cases/sets/GRN/izzet-locket.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/RNA/orzhov-locket.mtg"),
        include_str!("../../../compliance/cases/sets/RNA/orzhov-locket.check"),
    ),
    (
        include_str!("../../../compliance/cases/sets/RNA/azorius-locket.mtg"),
        include_str!("../../../compliance/cases/sets/RNA/azorius-locket.check"),
    ),
];

fn verify(cases: Vec<(String, u8, String)>) {
    let sources = cases
        .iter()
        .map(|(source, _, _)| source.as_bytes())
        .collect::<Vec<_>>();
    let mut execute = crate::adapter::fixture_session_for_sources(&sources).unwrap();
    for (source, code, expected) in cases {
        for path in [
            crate::ExecutionPath::Native,
            crate::ExecutionPath::PlayerView,
        ] {
            let result = execute(source.as_bytes(), "hybrid-activation-review", path);
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, code, "{path:?}: {source}\n{output}");
            assert!(
                !output.contains("no_priority"),
                "fixture priority error: {output}"
            );
            for fact in expected.lines().filter(|line| !line.is_empty()) {
                assert!(output.contains(fact), "{path:?}: missing {fact}");
            }
        }
    }
}

pub(crate) fn locket_mana_and_sacrifice_agree_for_both_recipients() {
    verify(
        LOCKETS
            .iter()
            .map(|(source, check)| ((*source).into(), 0, (*check).into()))
            .collect(),
    );
}

pub(crate) fn locket_costs_reject_underpayment_wrong_color_and_reusing_a_tapped_source() {
    let mut cases = Vec::new();
    for (source, _) in LOCKETS {
        let name = source
            .split(r#"card ""#)
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let colors: Vec<_> = ["source_a", "source_b"]
            .into_iter()
            .map(|name| {
                source
                    .split(&format!("A activate ${name} ability printed 1 producing "))
                    .nth(1)
                    .unwrap()
                    .split(';')
                    .next()
                    .unwrap()
            })
            .collect();
        let color = colors[0];
        // None of the assigned lockets can spend colorless mana on its hybrid cost.
        for mana in [format!("{color}: 3"), "colorless: 4".into()] {
            let fixture = format!(
                r#"compliance = 3;
                id = "foundation.mana.hybrid_locket_review";
                case = "Hybrid activation costs cannot be bypassed";
                rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22";
                defaults = isolated_action_v3;
                state {{ card "{name}" as $source {{ owner = A; controller = A; zone = battlefield; }} mana A = {{ {mana} }}; }}
                actions {{ A activate $source ability printed 2; }}"#
            );
            cases.push((fixture, 1, String::new()));
        }
        // Repeat the exact mana activation. The following spell may have no target.
        let action = format!("A activate $source_a ability printed 1 producing {color};");
        let (before, after) = source
            .split_once(&action)
            .expect("each Locket fixture activates source_a for its first color");
        let reused = format!("{before}{action}\n  {action}{after}");
        cases.push((reused, 1, String::new()));
        // One activation makes exactly one mana, in either offered color.
        for color in colors {
            let fixture = format!(
                r#"compliance = 3;
                id = "foundation.mana.hybrid_locket_review";
                case = "A single mana activation cannot pay two colored mana";
                rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22";
                defaults = isolated_action_v3;
                definitions {{ card @payment {{ name = "Generic Two Mana Proof"; types = [instant]; mana_cost = [colored {color} 2]; abilities {{ spell draw_cards 1; }} }} }}
                state {{ card "{name}" as $source {{ owner = A; controller = A; zone = battlefield; }} card @payment as $payment {{ owner = A; zone = hand; }} mana A = {{}}; }}
                actions {{ A activate $source ability printed 1 producing {color}; A cast $payment targeting A; }}"#
            );
            cases.push((fixture, 1, String::new()));
        }
        let tapped = format!(
            r#"compliance = 3;
            id = "foundation.mana.hybrid_locket_review";
            case = "The draw activation still requires an untapped source";
            rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22";
            defaults = isolated_action_v3;
            state {{ card "{name}" as $source {{ owner = A; controller = A; zone = battlefield; }} mana A = {{ {color}: 4 }}; }}
            actions {{ A activate $source ability printed 1 producing {color}; A activate $source ability printed 2; }}"#
        );
        cases.push((tapped, 1, String::new()));
    }
    verify(cases);
}

pub(crate) fn hopper_flying_is_source_local_and_expires_at_cleanup() {
    let mut cases = vec![(
        HOPPER.into(),
        0,
        include_str!("testdata/stream-hopper-probe.check").into(),
    )];
    // Without the second activation, the second Hopper cannot block a flyer.
    cases.push((
        HOPPER.replace("  A activate $hopper_blue ability printed 1;\n", ""),
        1,
        String::new(),
    ));
    for color in ["red", "blue"] {
        let fixture = HOPPER.replace("red: 1, blue: 1", &format!("{color}: 2"));
        cases.push((fixture.clone(), 0, "legal;".into()));
        // An end-step grant must be gone when the opponent attacks next turn.
        let expired = fixture
            .replace(
                "phase = precombat_main; step = none",
                "phase = ending; step = end",
            )
            .replace(
                "  mana A =",
                "  card \"Urza's Bauble\" as $draw { owner = B; zone = library; }\n  mana A =",
            )
            .replace("active = B;", "active = A;")
            .replace("upcoming = [A, B]", "upcoming = [B, A]")
            .replace(
                "started_with = B; passed = [B]",
                "started_with = A; passed = []",
            )
            .replace("  B pass priority;\n", "")
            .replace(
                "  B attack",
                "  A pass priority;\n  B pass priority;\n  B attack",
            );
        cases.push((expired, 1, String::new()));
    }
    verify(cases);
}

pub(crate) fn weird_hybrid_pumps_stack_expire_and_cannot_save_zero_toughness() {
    let mut cases = vec![(
        WEIRD.into(),
        0,
        include_str!("../../../compliance/cases/sets/RTR/frostburn-weird.check").into(),
    )];
    for color in ["red", "blue"] {
        let fixture = WEIRD.replace("red: 1, blue: 1", &format!("{color}: 2"));
        cases.push((
            fixture.clone(),
            0,
            "$weird.power = 3;\n$weird.toughness = 2;".into(),
        ));
        let expired = fixture.replace(
            "phase = precombat_main; step = none",
            "phase = ending; step = end",
        );
        cases.push((expired, 0, "$weird.power = 1;\n$weird.toughness = 4;\n$untouched.power = 1;\n$untouched.toughness = 4;".into()));
    }
    let dead = WEIRD.replace("red: 1, blue: 1", "red: 2, blue: 2")
        .replace("  A pass priority;", "  A activate $weird ability printed 1;\n  A activate $weird ability printed 1;\n  A pass priority;");
    cases.push((
        dead,
        0,
        "$weird.zone = A.graveyard;\n$untouched.zone = battlefield;".into(),
    ));
    cases.push((
        WEIRD.replace("red: 1, blue: 1", "green: 2"),
        1,
        String::new(),
    ));
    verify(cases);
}
