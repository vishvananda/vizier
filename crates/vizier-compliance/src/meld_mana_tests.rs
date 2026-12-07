//! A floating mana unit keeps its restriction independently of the source object.
#[test]
fn powerstone_leftover_mana_stays_restricted_after_sources_depart() {
    let prefix = r#"compliance = 3;
      id = "foundation.meld.leftover_restricted_mana";
      case = "Restricted mana survives source departure";
      rules = "mcr-2026-08-07"; oracle = "oracle-2026-08-22";
      defaults = isolated_action_v3;
      definitions {
        card @stone { name = "Generic Restricted Source"; types = [artifact]; oracle_text = "{T}: Add {C}. This mana can't be spent to cast nonartifact spells."; }
        card @artifact { name = "Generic Artifact Payment"; types = [artifact]; mana_cost = [colorless 1]; }
        card @spell { name = "Generic Nonartifact Payment"; types = [sorcery]; mana_cost = [colorless 1]; oracle_text = "You gain 1 life."; }
        card @destroy { name = "Generic Source Removal"; types = [instant]; oracle_text = "Destroy target artifact."; }
      }
      state {
        mana A = {};
        card @stone as $first { owner = A; controller = A; zone = battlefield; }
        card @stone as $second { owner = A; controller = A; zone = battlefield; }
      }
      actions {
        A activate $first ability printed 1;
        A activate $second ability printed 1;
        A cast @artifact as $paid;
        A cast @destroy as $remove_first targeting $first;
        A cast @destroy as $remove_second targeting $second;
    "#;
    let allowed = format!("{prefix} A cast @artifact as $remainder; }}");
    let refused = format!("{prefix} A cast @spell as $escape; }}");
    let mut execute =
        crate::adapter::fixture_session_for_sources(&[allowed.as_bytes(), refused.as_bytes()])
            .unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = execute(allowed.as_bytes(), "restricted-artifact-remainder", path);
        let output = String::from_utf8_lossy(&result.output);
        assert_eq!(result.code, 0, "{path:?}: {output}");
        for expected in [
            "$first.zone = A.graveyard;",
            "$second.zone = A.graveyard;",
            "$remainder.zone = battlefield;",
        ] {
            assert!(
                output.contains(expected),
                "{path:?}: missing {expected}: {output}"
            );
        }
        let result = execute(refused.as_bytes(), "restricted-nonartifact-remainder", path);
        assert_eq!(
            result.code,
            1,
            "{path:?}: {}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn tower_counts_both_subtypes_on_one_non_tower_land() {
    let compiler = crate::CasePackCompiler::for_named_cards(&["Urza's Tower"]).unwrap();
    crate::commander_foundation_tests::run_using(
        &compiler,
        include_str!("testdata/urzas-tower-overlapping-subtypes-original.mtg"),
        include_str!("testdata/urzas-tower-overlapping-subtypes-original.check"),
    );
}
