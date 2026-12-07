//! Eerie agrees through native and recipient execution at every issued boundary.
pub(crate) fn assert_foundation() {
    let paths: Vec<String> = [
        "compliance/cases/foundation/05-effects/eerie-room-cast-then-unlock.mtg",
        "compliance/cases/foundation/05-effects/eerie-room-reentry-resets-doors.mtg",
        "compliance/cases/foundation/05-effects/eerie-controlled-entry-life.mtg",
        "compliance/cases/foundation/05-effects/eerie-entry-draw.mtg",
        "compliance/cases/foundation/05-effects/eerie-entry-surveil.mtg",
        "compliance/cases/foundation/05-effects/eerie-near-misses.mtg",
        "compliance/cases/foundation/05-effects/eerie-room-first-door-near-miss.mtg",
        "compliance/cases/foundation/05-effects/eerie-room-paid-full-unlock.mtg",
        "compliance/cases/foundation/05-effects/eerie-target-player-mill.mtg",
        "compliance/cases/sets/DSK/balemurk-leech.mtg",
        "compliance/cases/sets/DSK/entity-tracker.mtg",
        "compliance/cases/sets/DSK/scrabbling-skullcrab.mtg",
        "compliance/cases/sets/DSK/skullsnap-nuisance.mtg",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let sources: Vec<Vec<u8>> = paths
        .iter()
        .map(|path| std::fs::read(root.join(path)).unwrap())
        .collect();
    let refs: Vec<&[u8]> = sources.iter().map(Vec::as_slice).collect();
    let mut run = crate::adapter::fixture_session_for_sources(&refs).unwrap();
    for (path, source) in paths.iter().zip(&sources) {
        let native = run(source, path, crate::ExecutionPath::Native);
        let recipient = run(source, path, crate::ExecutionPath::PlayerView);
        for (boundary, result) in [("native", &native), ("PlayerView", &recipient)] {
            let output = String::from_utf8_lossy(&result.output);
            assert_eq!(result.code, 0, "{boundary} {path}: {output}");
            let check = std::fs::read_to_string(root.join(path).with_extension("check")).unwrap();
            for expected in check.lines().filter(|line| !line.is_empty()) {
                assert!(
                    output.lines().any(|line| line == expected),
                    "{boundary} {path}: missing {expected}\n{output}"
                );
            }
        }
        assert_eq!(recipient.output, native.output, "observation {path}");
    }
}

// Private probes use the complete pinned Room source without changing the public pack.
// The passing player after a cast is B; the unlocking actor remains A.
#[test]
fn printed_door_cast_and_other_actor_agree_through_both_recipients() {
    let source = include_bytes!("testdata/room/printed-door-cast.mtg");
    let other = include_bytes!("testdata/room/printed-door-other-actor.mtg");
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(include_str!(
        "../../vizier-content-magic-compiler/src/compiler_room_printed_testdata.json"
    ))
    .unwrap();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &[source.as_slice(), other.as_slice()],
        &[oracle],
    )
    .unwrap();
    for (name, bytes, expected) in [
        (
            "cast",
            source.as_slice(),
            "$created_token_1.zone = battlefield;",
        ),
        (
            "other actor",
            other.as_slice(),
            "battlefield.objects = [$room];",
        ),
    ] {
        let native = run(bytes, name, crate::ExecutionPath::Native);
        let recipient = run(bytes, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{name}");
        let output = String::from_utf8_lossy(&native.output);
        assert!(
            output.lines().any(|line| line == expected),
            "{name}: missing {expected}\n{output}"
        );
    }
}

// These private scenarios retain a hypothetical full-lock/unlock effect solely to
// isolate the real Room's paid door, no-op and restoration observations.
#[test]
fn printed_paid_door_repeat_and_relock_agree_through_both_recipients() {
    let paid = include_bytes!("testdata/room/printed-door-paid.mtg").as_slice();
    let right = include_bytes!("testdata/room/printed-door-paid-right.mtg").as_slice();
    let repeat = include_bytes!("testdata/room/printed-door-repeat.mtg").as_slice();
    let relock = include_bytes!("testdata/room/printed-door-relock.mtg").as_slice();
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(include_str!(
        "../../vizier-content-magic-compiler/src/compiler_room_printed_testdata.json"
    ))
    .unwrap();
    let mut run = crate::adapter::fixture_session_for_sources_with_oracle(
        &[paid, right, repeat, relock],
        &[oracle],
    )
    .unwrap();
    for (name, bytes, expected) in [
        ("paid", paid, &["$created_token_1", "$room"][..]),
        ("right", right, &["$first", "$room", "$second"][..]),
        ("repeat", repeat, &["$created_token_1", "$room"][..]),
        (
            "relock",
            relock,
            &["$created_token_1", "$created_token_2", "$room"][..],
        ),
    ] {
        let native = run(bytes, name, crate::ExecutionPath::Native);
        let recipient = run(bytes, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            native.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        assert_eq!(
            recipient.code,
            0,
            "{name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output, "{name}");
        let output = String::from_utf8_lossy(&native.output);
        // Battlefield membership is unordered. The aliases still distinguish
        // the single/no-op unlock from the second trigger after relocking.
        let mut members: Vec<_> = output
            .lines()
            .find_map(|line| line.strip_prefix("battlefield.objects = ["))
            .and_then(|line| line.strip_suffix("];"))
            .unwrap_or_else(|| panic!("{name}: missing battlefield objects\n{output}"))
            .split(',')
            .map(str::trim)
            .collect();
        members.sort_unstable();
        assert_eq!(members.as_slice(), expected, "{name}: {output}");
        if name == "right" {
            for fact in [
                "$first.counter[\"+1/+1\"] = 1;",
                "$second.counter[\"+1/+1\"] = 1;",
            ] {
                assert!(output.lines().any(|line| line == fact), "{output}");
            }
        }
        assert!(
            output.lines().any(|line| line == "stack.objects = [];"),
            "{name}: {output}"
        );
    }
}

// Rebuild at the pending trigger after A pays and then passes: B now has
// priority, but A remains the controller of the ability and token.
#[test]
fn paid_door_pending_trigger_rebuilds_for_both_recipients() {
    use crate::player_view_sequence_tests::{checkpoint, pass, payment, rebuild, submit};
    use vizier_magic::{AbilityActivation, MagicCommand};
    let source = include_str!("testdata/room/printed-door-paid.mtg");
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(include_str!(
        "../../vizier-content-magic-compiler/src/compiler_room_printed_testdata.json"
    ))
    .unwrap();
    let compiler = crate::CasePackCompiler::for_named_cards_with_sources(
        &[
            "Grand Entryway // Elegant Rotunda",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
        &[oracle],
    )
    .unwrap();
    let parsed = crate::parse_input(source, "printed-door-paid-root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let room = fixture.objects["room"];
    let player_a = fixture.players["A"];
    let player_b = fixture.players["B"];
    let mut engine = fixture.engine;
    submit(
        &mut engine,
        player_a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: room,
                ability_ordinal: 1,
            },
        },
    );
    if engine.pending_payment().is_some() {
        payment(&mut engine, true);
    }
    assert!(
        engine.state().active_objects().any(|(_, object)| matches!(
            object.role,
            vizier_magic::state::ObjectRole::StackAbility(_)
        )),
        "paid unlock must create the printed door trigger"
    );
    pass(&mut engine);
    assert_eq!(
        crate::fixture_projection::rules_view(&engine, player_a)
            .priority
            .holder,
        Some(player_b)
    );
    for viewer in engine.players() {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut recipient = rebuild(&engine, &graph).unwrap();
        assert_eq!(recipient.semantic_reference_graph(viewer).unwrap(), graph);
        let mut native = checkpoint(&engine);
        pass(&mut native);
        pass(&mut recipient);
        for observer in engine.players() {
            assert_eq!(
                recipient.semantic_reference_graph(observer).unwrap(),
                native.semantic_reference_graph(observer).unwrap()
            );
        }
        let tokens = native
            .state()
            .active_objects()
            .filter_map(|(id, object)| object.is_token().then_some(id))
            .collect::<Vec<_>>();
        assert_eq!(
            tokens.len(),
            1,
            "one Glimmer after resolving the paid door trigger"
        );
        assert_eq!(
            native
                .current_characteristics(tokens[0])
                .unwrap()
                .controller,
            Some(player_a)
        );
    }
}

#[test]
fn printed_door_trigger_survives_departure_through_both_recipients() {
    let source = include_bytes!("testdata/room/printed-door-departure.mtg");
    let oracle: vizier_content_magic::CardSource = serde_json::from_str(include_str!(
        "../../vizier-content-magic-compiler/src/compiler_room_printed_testdata.json"
    ))
    .unwrap();
    let mut run =
        crate::adapter::fixture_session_for_sources_with_oracle(&[source.as_slice()], &[oracle])
            .unwrap();
    let native = run(
        source,
        "printed-door-departure",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "printed-door-departure",
        crate::ExecutionPath::PlayerView,
    );
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let output = String::from_utf8_lossy(&native.output);
    for fact in [
        "$room.zone = A.graveyard;",
        "$created_token_1.zone = battlefield;",
        "$created_token_1.controller = A;",
        "stack.objects = [];",
    ] {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}: {output}"
        );
    }
}

#[test]
fn same_room_eerie_originals_preserve_cast_and_unlock_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "eerie-room-cast-eerie-door",
            include_bytes!("testdata/eerie-same-room-original/cast-eerie-door.mtg"),
            include_str!("testdata/eerie-same-room-original/cast-eerie-door.check"),
        ),
        (
            "eerie-room-unlock-eerie-door",
            include_bytes!("testdata/eerie-same-room-original/unlock-eerie-door.mtg"),
            include_str!("testdata/eerie-same-room-original/unlock-eerie-door.check"),
        ),
    ]);
}
