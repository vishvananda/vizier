//! A sacrifice payment must commit before private discard selection or empty-hand completion.
use crate::ExecutionPath;

pub(super) fn source_payment_precedes_private_discard_and_survives_empty_hands() {
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases"
    ));
    let names = [
        "foundation/05-effects/unblocked-source-sacrifice-discard",
        "sets/FEM/mindstab-thrull",
        "sets/TMP/dauthi-mindripper",
        "foundation/05-effects/attached-combat-sacrifice-accepted",
        "foundation/05-effects/attached-combat-sacrifice-declined",
        "foundation/05-effects/attached-combat-sacrifice-self-target",
        "foundation/05-effects/attached-combat-sacrifice-noncombat",
    ];
    let mut run = crate::adapter::fixture_session_with_path();
    for name in names {
        let source = std::fs::read_to_string(root.join(format!("{name}.mtg"))).unwrap();
        let source = source.replace("tags = [", "tags = [\"boundary:recipient-root-order\", ");
        let check = std::fs::read_to_string(root.join(format!("{name}.check"))).unwrap();
        paired(&mut run, name, &source, &check);
        if name == "foundation/05-effects/unblocked-source-sacrifice-discard" {
            payment_is_already_committed_at_hand_choice(&source);
            let empty = source
                .lines()
                .filter(|line| {
                    ![
                        "as $retained",
                        "as $discard0",
                        "as $discard1",
                        "as $discard2",
                        "B choose for $mindripper",
                    ]
                    .iter()
                    .any(|part| line.contains(part))
                })
                .collect::<Vec<_>>()
                .join("\n");
            paired(
                &mut run,
                "sacrifice-with-empty-hand",
                &empty,
                "$mindripper.zone = A.graveyard;\n$declined.zone = battlefield;\nstack.objects = [];",
            );
        }
    }
}

fn paired(
    run: &mut impl FnMut(&[u8], &str, ExecutionPath) -> crate::AdapterResult,
    name: &str,
    source: &str,
    check: &str,
) {
    let native = run(source.as_bytes(), name, ExecutionPath::Native);
    let recipient = run(source.as_bytes(), name, ExecutionPath::PlayerView);
    for result in [&native, &recipient] {
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 0, "{name}: {output}");
        for fact in check.lines().filter(|line| line.contains(" = ")) {
            assert!(
                output.lines().any(|line| line.trim() == fact.trim()),
                "{name}: missing {fact}\n{output}"
            );
        }
    }
    assert_eq!(native.output, recipient.output, "{name}");
}

fn payment_is_already_committed_at_hand_choice(source: &str) {
    use vizier_protocol::vizier::test::compliance::v1 as proto;
    let parsed = crate::parse_input(source, "sacrifice-hand-choice-prefix").unwrap();
    let pack = crate::compile_fixture_pack(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let source = fixture.objects["mindripper"];
    let count = input
        .actions
        .iter()
        .position(|action| {
            action.actor.as_deref() == Some("B")
                && matches!(action.kind, Some(proto::action::Kind::Choose(_)))
        })
        .unwrap();
    let fixture =
        crate::execute::prefix_test_support::native_prefix(fixture, &input, count).unwrap();
    assert!(
        fixture.engine.state().objects().get(source).is_none(),
        "the source was sacrificed before requesting cards from the hand"
    );
    assert_eq!(
        fixture
            .engine
            .pending_object_group_decision()
            .unwrap()
            .player,
        fixture.players["B"]
    );
}
