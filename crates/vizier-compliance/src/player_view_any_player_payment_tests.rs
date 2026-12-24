//! Fixed any-player payments retain the current payer after each refusal.
use crate::player_view_sequence_tests::{checkpoint, pass, payment, ready, rebuild};

const FIXTURE: &str = r#"
compliance = 3;
id = "foundation.any-player-fixed-payment";
case = "Every player may pay a fixed resolution cost";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
state {
  player A { life = 20; }
  player B { life = 20; }
  turn {
    number = 2; active = A; phase = ending; step = end;
    upcoming = [B, A];
  }
  card "Island" as $library_a { owner = A; zone = library; }
  card "Island" as $library_b { owner = B; zone = library; }
  card "Icy Prison" as $prison {
    owner = B; controller = B; zone = battlefield;
  }
  card "Island" as $a_island_1 { owner = A; controller = A; zone = battlefield; }
  card "Island" as $a_island_2 { owner = A; controller = A; zone = battlefield; }
  card "Island" as $a_island_3 { owner = A; controller = A; zone = battlefield; }
  card "Island" as $b_island_1 { owner = B; controller = B; zone = battlefield; }
  card "Island" as $b_island_2 { owner = B; controller = B; zone = battlefield; }
  card "Island" as $b_island_3 { owner = B; controller = B; zone = battlefield; }
}
actions { A pass priority; }
"#;

#[test]
fn any_player_fixed_payment_agrees_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/ICE/icy-prison", 0)]);
}

#[test]
fn any_player_fixed_payment_rebuilds_every_payer() {
    for source in [
        FIXTURE.to_owned(),
        FIXTURE
            .replace(
                "player B { life = 20; }",
                "player B { life = 20; }\n  player C { life = 20; }\n  card \"Island\" as $c_island_1 { owner = C; controller = C; zone = battlefield; }\n  card \"Island\" as $c_island_2 { owner = C; controller = C; zone = battlefield; }\n  card \"Island\" as $c_island_3 { owner = C; controller = C; zone = battlefield; }\n  card \"Island\" as $library_c { owner = C; zone = library; }",
            )
            .replace("upcoming = [B, A];", "upcoming = [B, C, A];"),
    ] {
        let mut fixture = ready(&source);
        for _ in 0..32 {
            if fixture.engine.pending_payment().is_some() {
                break;
            }
            pass(&mut fixture.engine);
        }
        let mut payers = Vec::new();
        while let Some(pending) = fixture.engine.pending_payment() {
            let player = pending.player;
            assert!(
                !payers.contains(&player),
                "any-player payment repeated a payer"
            );
            payers.push(player);
            let original = checkpoint(&fixture.engine);
            let graph = original.semantic_reference_graph(player).unwrap();
            let root = rebuild(&original, &graph).expect("current fixed-cost payer root");
            assert_eq!(root.semantic_reference_graph(player).unwrap(), graph);
            for paid in [false, true] {
                let mut native = checkpoint(&original);
                let mut rebuilt = checkpoint(&root);
                payment(&mut native, paid);
                payment(&mut rebuilt, paid);
                loop {
                    for viewer in original.players() {
                        assert_eq!(
                            rebuilt.semantic_reference_graph(viewer).unwrap(),
                            native.semantic_reference_graph(viewer).unwrap(),
                            "payer {player:?}, paid {paid}, viewer {viewer:?}"
                        );
                    }
                    if native.pending_payment().is_none() {
                        break;
                    }
                    payment(&mut native, false);
                    payment(&mut rebuilt, false);
                }
            }
            let mut forged = graph.clone();
            forged.pending_payment.as_mut().unwrap().decision_player =
                if player == fixture.players["A"] {
                    fixture.players["B"]
                } else {
                    fixture.players["A"]
                };
            assert!(rebuild(&original, &forged).is_err());
            payment(&mut fixture.engine, false);
        }
        assert_eq!(payers.len(), fixture.engine.players().len());
        assert_eq!(payers.first(), Some(&fixture.players["B"]));
        assert!(payers.contains(&fixture.players["A"]));
    }
}
