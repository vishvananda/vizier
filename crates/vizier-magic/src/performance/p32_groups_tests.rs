use super::*;

const SOL_RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

#[test]
fn heterogeneous_fixed_sources_match_the_exhaustive_oracle() {
    let pack = CardPack::from_artifact(SUPPORTED_CARDPACK).expect("supported pack");
    let sources = [MOUNTAIN, SOL_RING, ISLAND, MOUNTAIN, SOL_RING, ISLAND];
    let (engine, subject) = build_engine(&pack, &sources, 0).expect("mixed fixture");
    let selected = engine
        .profiling_auto_pay_plan(
            PLAYER,
            subject,
            &[ManaRequirement::Colored(Color::Red, 1_i64.into())],
            &[],
        )
        .expect("red source")[0];
    let mut costs = (0..=9)
        .map(|cost| vec![ManaRequirement::Generic(i64::from(cost).into())])
        .collect::<Vec<_>>();
    costs.push(vec![
        ManaRequirement::Colored(Color::Red, 2_i64.into()),
        ManaRequirement::Generic(3_i64.into()),
    ]);
    costs.push(vec![
        ManaRequirement::Colored(Color::Blue, 1_i64.into()),
        ManaRequirement::Generic(4_i64.into()),
    ]);
    costs.push(vec![ManaRequirement::Colored(Color::Green, 1_i64.into())]);
    for requirements in costs {
        for (preselected, protected) in [
            (Vec::new(), Vec::new()),
            (Vec::new(), vec![selected.source]),
            (vec![selected], Vec::new()),
        ] {
            let production = engine.profiling_auto_pay_plan_with_selected(
                PLAYER,
                subject,
                &requirements,
                &preselected,
                &protected,
            );
            let exhaustive = engine.profiling_exhaustive_auto_pay_plan_with_selected(
                PLAYER,
                subject,
                &requirements,
                &preselected,
                &protected,
            );
            assert_eq!(
                production, exhaustive,
                "cost {requirements:?}, selected {preselected:?}, protected {protected:?}"
            );
        }
    }
}

#[test]
fn thirty_two_mixed_sources_search_groups_without_exhausting_the_limit() {
    let pack = CardPack::from_artifact(SUPPORTED_CARDPACK).expect("supported pack");
    let sources = [MOUNTAIN, SOL_RING]
        .into_iter()
        .cycle()
        .take(32)
        .collect::<Vec<_>>();
    let (engine, subject) = build_engine(&pack, &sources, 0).expect("32-source mixed fixture");
    crate::state::profile::begin_transition_counts();
    let plan = engine.profiling_auto_pay_plan(
        PLAYER,
        subject,
        &[ManaRequirement::Generic(7_i64.into())],
        &[],
    );
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(plan.as_ref().map(Vec::len), Some(4));
    assert_eq!(counts.payment_limit_exhaustions, 0);
    assert_eq!(counts.payment_equivalent_sources_collapsed, 30);
    assert!(counts.payment_nodes_visited < 100);
    assert!(counts.payment_branches_pruned > 30_000);
}
