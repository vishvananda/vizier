//! Spree shares native and recipient mode, target and payment continuations.
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::state::ModeId;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
};

const SPREE_WITH_ZERO_COST_MODE: &str = include_str!("testdata/spree-three-modes.mtg");

pub(super) fn foundation_agrees_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/02-casting/spree-artifact-mode", 0),
        ("foundation/02-casting/spree-both-modes", 0),
        ("foundation/02-casting/spree-cost-reduction", 0),
        ("foundation/02-casting/spree-cost-reduction-once", 1),
        ("foundation/02-casting/spree-damage-mode", 0),
        ("foundation/02-casting/spree-duplicate-mode", 1),
        ("foundation/02-casting/spree-no-modes", 1),
        ("foundation/02-casting/spree-ordinary-modal-near-miss", 1),
        ("foundation/02-casting/spree-printed-order", 0),
        ("foundation/02-casting/spree-sum-unpaid", 1),
        ("foundation/02-casting/spree-unpaid", 1),
        ("foundation/02-casting/spree-unselected-target", 0),
        ("foundation/02-casting/spree-wrong-color", 1),
    ]);
}

fn submit(engine: &mut MagicEngine, player: PlayerId, command: MagicCommand) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: engine
            .pending_command_id()
            .unwrap_or_else(|| ClientCommandId(engine.state().revision().0 + 500)),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, command);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedModes(_)
                | MagicOutcome::SuspendedPayment(_)
        ),
        "{outcome:?}"
    );
}

fn advance(engine: &mut MagicEngine) {
    if let Some(pending) = engine.pending_mode_decision() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChooseModes {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                modes: vec![ModeId(3), ModeId(1), ModeId(2)],
            },
        );
    } else if let Some(pending) = engine.pending_payment() {
        submit(
            engine,
            pending.player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
    } else {
        crate::player_view_sequence_tests::pass(engine);
    }
}

pub(super) fn selected_costs_and_modes_survive_independent_recipient_roots() {
    let mut fixture = crate::player_view_sequence_tests::ready(SPREE_WITH_ZERO_COST_MODE);
    let payer = fixture.players["A"];
    for boundary in 0..6 {
        for viewer in fixture.engine.players() {
            let graph = fixture.engine.semantic_reference_graph(viewer).unwrap();
            let rebuilt = crate::player_view_sequence_tests::rebuild(&fixture.engine, &graph);
            if [1, 2].contains(&boundary) && viewer != payer {
                assert!(matches!(
                    rebuilt,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ));
                continue;
            }
            let mut root = rebuilt.unwrap_or_else(|error| {
                panic!("Spree boundary {boundary}, viewer {viewer:?}: {error:?}")
            });
            for recipient in fixture.engine.players() {
                assert_eq!(
                    root.semantic_reference_graph(recipient).unwrap(),
                    fixture.engine.semantic_reference_graph(recipient).unwrap()
                );
            }
            if boundary > 0 && boundary < 5 {
                let mut native = crate::player_view_sequence_tests::checkpoint(&fixture.engine);
                advance(&mut native);
                advance(&mut root);
                for recipient in fixture.engine.players() {
                    assert_eq!(
                        native.semantic_reference_graph(recipient).unwrap(),
                        root.semantic_reference_graph(recipient).unwrap()
                    );
                }
            }
        }
        if boundary == 0 {
            submit(
                &mut fixture.engine,
                payer,
                MagicCommand::CastSpell {
                    object: fixture.objects["subject"],
                },
            );
        } else if boundary < 5 {
            advance(&mut fixture.engine);
        }
    }
    assert_eq!(
        fixture
            .engine
            .semantic_reference_graph(payer)
            .unwrap()
            .players
            .iter()
            .find(|player| player.id == payer)
            .unwrap()
            .life
            .get(),
        29
    );
}

#[test]
fn hypothetical_zero_cost_spree_mode_agrees_through_both_boundaries() {
    let cases = [
        (
            include_str!("testdata/spree-subset-modes.mtg"),
            include_str!("testdata/spree-subset-modes.check"),
        ),
        (
            include_str!("testdata/spree-three-modes.mtg"),
            include_str!("testdata/spree-three-modes.check"),
        ),
    ];
    let mut run =
        crate::adapter::fixture_session_for_sources(&cases.map(|(source, _)| source.as_bytes()))
            .expect("compile private zero-cost Spree fixtures");
    for (source, expected) in cases {
        let native = run(
            source.as_bytes(),
            "zero-cost Spree",
            crate::ExecutionPath::Native,
        );
        let recipient = run(
            source.as_bytes(),
            "zero-cost Spree",
            crate::ExecutionPath::PlayerView,
        );
        let output = String::from_utf8_lossy(&native.output);
        assert_eq!(native.code, 0, "{output}");
        assert_eq!(
            recipient.code,
            0,
            "{}",
            String::from_utf8_lossy(&recipient.output)
        );
        assert_eq!(recipient.output, native.output);
        for fact in expected.lines().skip(1) {
            assert!(
                output.lines().any(|line| line == fact),
                "missing {fact}: {output}"
            );
        }
    }
}

/// Synthetic combination has no printed Oracle exemplar; preserve its exact cost-order proof here.
#[test]
fn affinity_reduces_aggregated_spree_once() {
    const LEGAL: &str = r#"compliance = 3;
id = "foundation.spree.cost_reduction";
case = "Spree cost reduction applies once to the aggregate cost";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["spree", "modal", "additional-cost"];
covers = ["601.2b", "601.2c", "601.2f", "601.2h", "608.2c", "702.172a"];

definitions {
  card @subject { name = "Generic Spree Subject"; mana_cost = [colored red 1]; types = [instant]; oracle_text = "Affinity for artifacts\nSpree (Choose one or more additional costs.)\n+ {2} — Generic Spree Subject deals 4 damage to target creature.\n+ {1}{G} — Destroy target artifact."; }
  card @creature { name = "Generic Sturdy Target"; types = [creature]; power = 1; toughness = 9; }
  card @artifact { name = "Generic Artifact Target"; types = [artifact]; }
}

state {
  card @subject as $subject { owner = A; zone = hand; }
  card @creature as $creature { owner = B; controller = B; zone = battlefield; }
  card @artifact as $reducer { owner = A; controller = A; zone = battlefield; }
  card @artifact as $artifact { owner = B; controller = B; zone = battlefield; }
  mana A = { red: 1, green: 1, colorless: 2 };
}

actions {
  A cast $subject choosing { mode_group 1 = [mode 2, mode 1]; target_group 1 = [$creature]; target_group 2 = [$artifact]; };
}
"#;
    const UNDERPAID: &str = r#"compliance = 3;
id = "foundation.spree.cost_reduction_once";
case = "Spree cost reduction applies once to the aggregate cost";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["spree", "modal", "additional-cost"];
covers = ["601.2b", "601.2c", "601.2f", "601.2h", "608.2c", "702.172a"];

definitions {
  card @subject { name = "Generic Spree Subject"; mana_cost = [colored red 1]; types = [instant]; oracle_text = "Affinity for artifacts\nSpree (Choose one or more additional costs.)\n+ {2} — Generic Spree Subject deals 4 damage to target creature.\n+ {1}{G} — Destroy target artifact."; }
  card @creature { name = "Generic Sturdy Target"; types = [creature]; power = 1; toughness = 9; }
  card @artifact { name = "Generic Artifact Target"; types = [artifact]; }
}

state {
  card @subject as $subject { owner = A; zone = hand; }
  card @creature as $creature { owner = B; controller = B; zone = battlefield; }
  card @artifact as $reducer { owner = A; controller = A; zone = battlefield; }
  card @artifact as $artifact { owner = B; controller = B; zone = battlefield; }
  mana A = { red: 1, green: 1, colorless: 1 };
}

actions {
  A cast $subject choosing { mode_group 1 = [mode 2, mode 1]; target_group 1 = [$creature]; target_group 2 = [$artifact]; };
}
"#;
    let sources = [LEGAL.as_bytes(), UNDERPAID.as_bytes()];
    let mut run = crate::adapter::fixture_session_for_sources(&sources)
        .expect("compile the synthetic compound cost cases");
    for (name, source, expected) in [("spree-paid", LEGAL, 0), ("spree-underpaid", UNDERPAID, 1)] {
        let native = run(source.as_bytes(), name, crate::ExecutionPath::Native);
        let recipient = run(source.as_bytes(), name, crate::ExecutionPath::PlayerView);
        assert_eq!(native.code, expected, "{name} native: {:?}", native.output);
        assert_eq!(
            recipient.code, expected,
            "{name} recipient: {:?}",
            recipient.output
        );
        if expected == 0 {
            assert_eq!(native.output, recipient.output, "{name} observations");
            let observation = String::from_utf8_lossy(&native.output);
            assert!(
                observation.contains("$creature.damage = 4;"),
                "{name}: {observation}"
            );
            assert!(
                observation.contains("$artifact.zone = B.graveyard;"),
                "{name}: {observation}"
            );
            assert!(
                observation.contains("$subject.zone = A.graveyard;"),
                "{name}: {observation}"
            );
        }
    }
}

#[test]
fn exact_hypothetical_spree_toughness_before_damage_agrees_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original printed-order toughness and damage with colored surcharge",
        include_bytes!("testdata/spree-printed-order-original.mtg"),
        include_str!("testdata/spree-printed-order-original.check"),
    )]);
}

#[test]
fn original_spree_wrong_color_is_preserved_through_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original red base and green additional cost",
        include_bytes!("testdata/spree-wrong-color-original.mtg"),
        include_str!("testdata/spree-wrong-color-original.check"),
    )]);
}
