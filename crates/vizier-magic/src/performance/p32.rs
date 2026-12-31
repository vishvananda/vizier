use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

use serde::Serialize;
use vizier_content_magic::content_parts::supported_playtest_pack;
use vizier_core::{MatchId, ObjectId, PlayerId, ValidateDomain};

use super::fixture;
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::state::{
    CardLikeRepresentation, Color, ManaExpiry, ManaKind, ManaRequirement, ManaUnit,
    ObjectReference, ObjectRole, ZoneKind,
};
use crate::{CardPack, DefinitionId, ExecutionMode, MagicEngine};

#[cfg(test)]
#[path = "p32_groups_tests.rs"]
mod grouped_tests;

const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/vertical-slice.vzc"
));
pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BIRDS: &str = "d3a0b660-358c-41bd-9cd2-41fbf3491b1a";
const BLACK_LOTUS: &str = "5089ec1a-f881-4d55-af14-5d996171203b";
const CELESTIAL_PRISM: &str = "eb228a6c-bceb-45c3-a258-3f209682e1c6";
const CONDITIONAL_LANDS: [&str; 3] = [
    "33e85a8a-86df-4cdc-a9cc-8cbabe92c3c0",
    "e11966cd-2ee3-4df4-b099-abf42dcdf0db",
    "32fbb638-ab14-4e8b-a07a-d4c44e3496f2",
];
pub(super) const PLAYER: PlayerId = PlayerId(1);

#[derive(Debug, Serialize)]
pub struct PaymentSearchReport {
    supported_cardpack_sha256: String,
    conditional_sources_available: bool,
    checked_production_equivalent: bool,
    variants: Vec<PaymentSearchVariantReport>,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct PaymentSearchAllocationReport {
    supported_cardpack_sha256: String,
    conditional_sources_available: bool,
    variants: Vec<PaymentSearchAllocationVariantReport>,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
struct PaymentSearchAllocationVariantReport {
    label: &'static str,
    source_count: usize,
    preselected_sources: usize,
    searches: usize,
    selected_sources: Option<usize>,
    live_objects: usize,
    live_effects: usize,
    allocation: super::allocation::AllocationReport,
}

#[derive(Debug, Serialize)]
struct PaymentSearchVariantReport {
    label: &'static str,
    source_count: usize,
    preselected_sources: usize,
    option_count: usize,
    cost: &'static str,
    selected_sources: Option<usize>,
    samples: usize,
    query: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<PaymentSearchReport, PerformanceError> {
    let packs = FixturePacks::load(config)?;
    let variants = variant_specs(packs.conditional_sources_available)
        .iter()
        .map(|spec| run_variant(config, packs.get(spec.pack), spec))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PaymentSearchReport {
        supported_cardpack_sha256: packs.supported_sha256,
        conditional_sources_available: packs.conditional_sources_available,
        checked_production_equivalent: true,
        variants,
    })
}

#[derive(Clone, Copy)]
enum FixturePack {
    Vertical,
    Supported,
}

/// The digest of the one file that commits to every row of a pack: the
/// artifact itself, or the descriptor of a release directory.
fn pack_sha256(path: &Path) -> Result<String, PerformanceError> {
    let file = if path.is_dir() {
        path.join("release.bin")
    } else {
        path.to_path_buf()
    };
    let bytes = std::fs::read(file)
        .map_err(|error| workload_error(format!("P32 supported cardpack: {error}")))?;
    Ok(super::sha256_hex(&bytes))
}

struct FixturePacks {
    vertical: CardPack,
    supported: CardPack,
    supported_sha256: String,
    conditional_sources_available: bool,
}

impl FixturePacks {
    fn load(config: &PerformanceConfig) -> Result<Self, PerformanceError> {
        let path = config
            .payment_cardpack
            .clone()
            .unwrap_or_else(supported_playtest_pack);
        let supported = CardPack::load(&path, None)
            .map_err(|error| workload_error(format!("P32 supported cardpack: {error}")))?;
        let conditional_sources_available = CONDITIONAL_LANDS
            .iter()
            .all(|oracle| definition(&supported, oracle).is_ok());
        if config.payment_cardpack.is_some() && !conditional_sources_available {
            return Err(workload_error(
                "P32 supplied cardpack must include all three conditional mana sources",
            ));
        }
        Ok(Self {
            vertical: CardPack::from_artifact(CARDPACK)
                .map_err(|error| workload_error(format!("P32 cardpack: {error}")))?,
            supported,
            supported_sha256: pack_sha256(&path)?,
            conditional_sources_available,
        })
    }

    fn get(&self, pack: FixturePack) -> &CardPack {
        match pack {
            FixturePack::Vertical => &self.vertical,
            FixturePack::Supported => &self.supported,
        }
    }
}

fn variant_specs(conditional_sources_available: bool) -> Vec<VariantSpec> {
    let mut variants = [(30, 2), (30, 3), (32, 2), (32, 3)]
        .into_iter()
        .map(|(sources, cost)| VariantSpec {
            label: if sources == 30 && cost == 2 {
                "mountains-30-generic-2"
            } else if sources == 30 {
                "mountains-30-generic-3"
            } else if cost == 2 {
                "mountains-32-generic-2"
            } else {
                "mountains-32-generic-3"
            },
            pack: FixturePack::Vertical,
            sources: vec![MOUNTAIN; sources],
            requirements: vec![ManaRequirement::Generic(i64::from(cost).into())],
            cost: if cost == 2 { "{2}" } else { "{3}" },
            protect_preferred: false,
            preselected_sources: 0,
            floating_colorless: 0,
            expected_selected_sources: usize::try_from(cost).expect("positive cost"),
        })
        .collect::<Vec<_>>();
    variants.push(VariantSpec {
        pack: FixturePack::Supported,
        label: "mountains-32-generic-3-protected",
        expected_selected_sources: 3,
        sources: vec![MOUNTAIN; 32],
        requirements: vec![ManaRequirement::Generic(3_i64.into())],
        cost: "{3}, preferred source protected",
        protect_preferred: true,
        preselected_sources: 0,
        floating_colorless: 0,
    });
    variants.push(VariantSpec {
        pack: FixturePack::Supported,
        label: "birds-30-five-color",
        expected_selected_sources: 5,
        sources: vec![BIRDS; 30],
        requirements: vec![
            ManaRequirement::Colored(Color::White, 1_i64.into()),
            ManaRequirement::Colored(Color::Blue, 1_i64.into()),
            ManaRequirement::Colored(Color::Black, 1_i64.into()),
            ManaRequirement::Colored(Color::Red, 1_i64.into()),
            ManaRequirement::Colored(Color::Green, 1_i64.into()),
        ],
        cost: "{W}{U}{B}{R}{G}",
        protect_preferred: false,
        preselected_sources: 0,
        floating_colorless: 0,
    });
    variants.push(VariantSpec {
        pack: FixturePack::Supported,
        label: "black-lotus-30-red-3",
        expected_selected_sources: 1,
        sources: vec![BLACK_LOTUS; 30],
        requirements: vec![ManaRequirement::Colored(Color::Red, 3_i64.into())],
        cost: "{R}{R}{R}",
        protect_preferred: false,
        preselected_sources: 0,
        floating_colorless: 0,
    });
    variants.push(VariantSpec {
        pack: FixturePack::Supported,
        label: "celestial-prism-30-red-1",
        expected_selected_sources: 1,
        sources: vec![CELESTIAL_PRISM; 30],
        requirements: vec![ManaRequirement::Colored(Color::Red, 1_i64.into())],
        cost: "{R} from two floating {C}",
        protect_preferred: false,
        preselected_sources: 0,
        floating_colorless: 2,
    });
    variants.push(VariantSpec {
        pack: FixturePack::Supported,
        label: "mountains-32-generic-3-preselected",
        expected_selected_sources: 3,
        sources: vec![MOUNTAIN; 32],
        requirements: vec![ManaRequirement::Generic(3_i64.into())],
        cost: "{3}, one source preselected",
        protect_preferred: false,
        preselected_sources: 1,
        floating_colorless: 0,
    });
    if conditional_sources_available {
        for enhanced in [false, true] {
            variants.push(VariantSpec {
                expected_selected_sources: 3,
                pack: FixturePack::Supported,
                label: if enhanced {
                    "conditional-32-generic-7"
                } else {
                    "conditional-32-missing-subtypes-generic-3"
                },
                sources: if enhanced {
                    CONDITIONAL_LANDS.into_iter().cycle().take(32).collect()
                } else {
                    vec![CONDITIONAL_LANDS[0]; 32]
                },
                requirements: vec![ManaRequirement::Generic(if enhanced {
                    7_i64.into()
                } else {
                    3_i64.into()
                })],
                cost: if enhanced {
                    "{7}, all subtype conditions satisfied"
                } else {
                    "{3}, required companion subtypes absent"
                },
                protect_preferred: false,
                preselected_sources: 0,
                floating_colorless: 0,
            });
        }
    }
    variants
}

struct VariantSpec {
    expected_selected_sources: usize,
    label: &'static str,
    pack: FixturePack,
    sources: Vec<&'static str>,
    requirements: Vec<ManaRequirement>,
    cost: &'static str,
    protect_preferred: bool,
    preselected_sources: usize,
    floating_colorless: i64,
}

fn run_variant(
    config: &PerformanceConfig,
    pack: &CardPack,
    spec: &VariantSpec,
) -> Result<PaymentSearchVariantReport, PerformanceError> {
    let source_count = spec.sources.len();
    let (engine, subject) = build_engine(pack, &spec.sources, spec.floating_colorless)?;
    let selected = preselected_activations(&engine, subject, spec)?;
    let protected = if spec.protect_preferred {
        engine
            .profiling_auto_pay_plan_with_selected(
                PLAYER,
                subject,
                &spec.requirements,
                &selected,
                &[],
            )
            .and_then(|plan| plan.first().map(|activation| activation.source))
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let expected = engine.profiling_auto_pay_plan_with_selected(
        PLAYER,
        subject,
        &spec.requirements,
        &selected,
        &protected,
    );
    let mut checked = engine.clone();
    if expected.as_ref().map(Vec::len) != Some(spec.expected_selected_sources) {
        return Err(workload_error(format!(
            "P32 {} expected {} payment sources, got {:?}",
            spec.label,
            spec.expected_selected_sources,
            expected.as_ref().map(Vec::len)
        )));
    }
    checked.set_execution_mode(ExecutionMode::Checked);
    let checked_expected = checked.profiling_auto_pay_plan_with_selected(
        PLAYER,
        subject,
        &spec.requirements,
        &selected,
        &protected,
    );
    if checked_expected != expected {
        return Err(workload_error(format!(
            "P32 {} checked and production plans do not match",
            spec.label
        )));
    }

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(config.query_samples);
    for _ in 0..config.query_samples {
        let started = Instant::now();
        let plan = engine.profiling_auto_pay_plan_with_selected(
            PLAYER,
            subject,
            &spec.requirements,
            &selected,
            &protected,
        );
        timings.push(started.elapsed());
        if plan != expected {
            return Err(workload_error("P32 payment search is nondeterministic"));
        }
        black_box(plan);
    }
    let counters = crate::state::profile::finish_transition_counts();
    if super::diagnostic_counts_enabled()
        && (counters.payment_searches != config.query_samples
            || counters.payment_sources
                != config.query_samples * source_count.saturating_sub(selected.len())
            || !counters
                .payment_options
                .is_multiple_of(config.query_samples))
    {
        return Err(workload_error(format!(
            "P32 counters do not describe the workload: {counters:?}"
        )));
    }
    Ok(PaymentSearchVariantReport {
        label: spec.label,
        source_count,
        preselected_sources: selected.len(),
        option_count: counters.payment_options / config.query_samples,
        cost: spec.cost,
        selected_sources: expected.as_ref().map(Vec::len),
        samples: config.query_samples,
        query: summarize(timings),
        counters,
    })
}

fn preselected_activations(
    engine: &MagicEngine,
    subject: ObjectId,
    spec: &VariantSpec,
) -> Result<Vec<crate::ManaAbilityActivation>, PerformanceError> {
    if spec.preselected_sources == 0 {
        return Ok(Vec::new());
    }
    let count = i64::try_from(spec.preselected_sources)
        .map_err(|_| workload_error("P32 preselected source count does not fit i64"))?;
    let selected = engine
        .profiling_auto_pay_plan(
            PLAYER,
            subject,
            &[ManaRequirement::Generic(count.into())],
            &[],
        )
        .ok_or_else(|| workload_error("P32 could not select initial mana sources"))?;
    if selected.len() != spec.preselected_sources {
        return Err(workload_error(
            "P32 selected the wrong initial source count",
        ));
    }
    Ok(selected)
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    config: &PerformanceConfig,
) -> Result<PaymentSearchAllocationReport, PerformanceError> {
    let packs = FixturePacks::load(config)?;
    let specs = variant_specs(packs.conditional_sources_available);
    let variants = specs
        .iter()
        .map(|spec| measure_variant_allocations(packs.get(spec.pack), spec, config.enforce_budgets))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(PaymentSearchAllocationReport {
        supported_cardpack_sha256: packs.supported_sha256,
        conditional_sources_available: packs.conditional_sources_available,
        variants,
    })
}

#[cfg(feature = "allocation-profiling")]
fn measure_variant_allocations(
    pack: &CardPack,
    spec: &VariantSpec,
    enforce_budgets: bool,
) -> Result<PaymentSearchAllocationVariantReport, PerformanceError> {
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("P32 allocation window: {error}")))?;
    let (engine, subject) = build_engine(pack, &spec.sources, spec.floating_colorless)?;
    let selected = preselected_activations(&engine, subject, spec)?;
    let protected = if spec.protect_preferred {
        engine
            .profiling_auto_pay_plan_with_selected(
                PLAYER,
                subject,
                &spec.requirements,
                &selected,
                &[],
            )
            .and_then(|plan| plan.first().map(|activation| activation.source))
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let searches =
        usize::from(spec.protect_preferred) + usize::from(spec.preselected_sources > 0) + 1;
    let plan = engine.profiling_auto_pay_plan_with_selected(
        PLAYER,
        subject,
        &spec.requirements,
        &selected,
        &protected,
    );
    let selected_sources = plan.as_ref().map(Vec::len);
    if selected_sources != Some(spec.expected_selected_sources) {
        return Err(workload_error(format!(
            "P32 {} allocation fixture did not produce the expected payment",
            spec.label
        )));
    }
    black_box(&plan);
    drop(plan);
    drop(protected);
    drop(selected);
    let live_objects = engine.state.objects().len();
    let live_effects = engine.state.effects().len();
    let retained = window.checkpoint();
    drop(engine);
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "P32 {} allocation window is unbalanced: {allocation:?}",
            spec.label
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "P32 {} match-owned peak {} bytes exceeds 4 MiB",
            spec.label,
            allocation.peak_live_bytes()
        )));
    }
    Ok(PaymentSearchAllocationVariantReport {
        label: spec.label,
        source_count: spec.sources.len(),
        preselected_sources: spec.preselected_sources,
        searches,
        selected_sources,
        live_objects,
        live_effects,
        allocation,
    })
}

pub(super) fn build_engine(
    pack: &CardPack,
    source_oracles: &[&str],
    floating_colorless: i64,
) -> Result<(MagicEngine, ObjectId), PerformanceError> {
    let bears = definition(pack, BEARS)?;
    let mut red_deck = vec![bears];
    red_deck.extend(
        source_oracles
            .iter()
            .map(|oracle| definition(pack, oracle))
            .collect::<Result<Vec<_>, _>>()?,
    );
    let source_count = source_oracles.len();
    let green_deck = vec![bears; source_count + 1];
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"runtime-p32-----"),
        [61; 32],
        pack.clone(),
        [(PLAYER, red_deck), (PlayerId(2), green_deck)],
        source_count + 1,
    )
    .map_err(|error| workload_error(format!("P32 setup: {error}")))?;
    engine.set_execution_mode(ExecutionMode::Production);

    let game = engine.state.root_game;
    let instance = engine.state.instances.get(game).expect("P32 root game");
    let hand = instance
        .players
        .get(&PLAYER)
        .expect("P32 player")
        .regions
        .hand;
    let battlefield = instance
        .regions
        .iter()
        .find_map(|(id, region)| (region.kind == ZoneKind::Battlefield).then_some(id))
        .expect("P32 battlefield");
    let objects = engine
        .state
        .instances
        .get(game)
        .and_then(|instance| instance.regions.get(hand))
        .expect("P32 hand")
        .loose_objects
        .to_vec();
    let mut sources = Vec::new();
    let mut subject = None;
    for object in objects {
        let definition = engine
            .state
            .objects()
            .get(object)
            .and_then(|state| state.representation.card_like())
            .and_then(CardLikeRepresentation::card_definition);
        if definition == Some(bears) {
            subject = Some(object);
        } else {
            sources.push(object);
        }
    }
    if sources.len() != source_count {
        return Err(workload_error("P32 did not find every mana source"));
    }
    let subject = subject.ok_or_else(|| workload_error("P32 subject is missing"))?;
    engine
        .state
        .instances
        .get_mut(game)
        .and_then(|instance| instance.regions.get_mut(hand))
        .expect("P32 hand")
        .loose_objects
        .retain(|object| !sources.contains(object));
    engine
        .state
        .instances
        .get_mut(game)
        .and_then(|instance| instance.regions.get_mut(battlefield))
        .expect("P32 battlefield")
        .loose_objects
        .extend(sources.iter().copied());
    for source in &sources {
        let object = engine
            .state
            .objects_mut()
            .get_mut(*source)
            .expect("P32 source");
        object.location.region = battlefield;
        object.role = ObjectRole::Permanent(fixture::permanent(PLAYER, false));
    }
    if floating_colorless > 0 {
        engine
            .state
            .instances
            .get_mut(game)
            .and_then(|instance| instance.players.get_mut(&PLAYER))
            .expect("P32 player")
            .mana
            .push(ManaUnit {
                kind: ManaKind::Colorless,
                amount: floating_colorless.into(),
                source: ObjectReference::Live(subject),
                produced_by: vizier_core::EventSeq(0),
                restrictions: Vec::new(),
                riders: Vec::new(),
                snow: false,
                cast_only: None,
                expires: ManaExpiry::Never,
            });
    }
    engine
        .state
        .validate()
        .map_err(|error| workload_error(format!("P32 validation: {error}")))?;
    Ok((engine, subject))
}

fn definition(pack: &CardPack, oracle: &str) -> Result<DefinitionId, PerformanceError> {
    pack.id_for_oracle(oracle)
        .ok_or_else(|| workload_error(format!("P32 definition {oracle} is missing")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_handles_three_mana_without_exhausting_the_visit_limit() {
        let report = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("P32 report");
        assert_eq!(
            report.variants.len(),
            if report.conditional_sources_available {
                11
            } else {
                9
            }
        );
        for variant in report.variants.iter().skip(9) {
            assert_eq!(variant.selected_sources, Some(3));
            assert_eq!(variant.counters.payment_limit_exhaustions, 0);
        }
        assert_eq!(report.variants[0].selected_sources, Some(2));
        assert_eq!(report.variants[1].selected_sources, Some(3));
        assert_eq!(report.variants[2].selected_sources, Some(2));
        assert_eq!(report.variants[3].selected_sources, Some(3));
        assert_eq!(report.variants[4].selected_sources, Some(3));
        assert_eq!(report.variants[5].selected_sources, Some(5));
        assert_eq!(report.variants[6].selected_sources, Some(1));
        assert_eq!(report.variants[7].selected_sources, Some(1));
        assert_eq!(report.variants[8].selected_sources, Some(3));
        assert_eq!(report.variants[8].preselected_sources, 1);
        assert_eq!(report.variants[1].counters.payment_limit_exhaustions, 0);
        assert_eq!(report.variants[3].counters.payment_limit_exhaustions, 0);
        assert_eq!(report.variants[5].counters.payment_limit_exhaustions, 0);
        assert_eq!(
            report.variants[3]
                .counters
                .payment_equivalent_sources_collapsed,
            31
        );
    }

    #[test]
    fn production_search_matches_the_small_exhaustive_oracle() {
        let pack = CardPack::from_artifact(CARDPACK).expect("P32 cardpack");
        let (engine, subject) = build_engine(&pack, &[MOUNTAIN; 8], 0).expect("P32 small fixture");
        let selected = engine
            .profiling_auto_pay_plan(
                PLAYER,
                subject,
                &[ManaRequirement::Generic(1_i64.into())],
                &[],
            )
            .expect("one-source payment")[0];
        let protected = selected.source;
        for cost in 0..=8 {
            let requirements = [ManaRequirement::Generic(i64::from(cost).into())];
            let production =
                engine.profiling_auto_pay_plan(PLAYER, subject, &requirements, &[protected]);
            let exhaustive = engine.profiling_exhaustive_auto_pay_plan(
                PLAYER,
                subject,
                &requirements,
                &[protected],
            );
            assert_eq!(production, exhaustive, "generic cost {cost}");

            let production = engine.profiling_auto_pay_plan_with_selected(
                PLAYER,
                subject,
                &requirements,
                &[selected],
                &[],
            );
            let exhaustive = engine.profiling_exhaustive_auto_pay_plan_with_selected(
                PLAYER,
                subject,
                &requirements,
                &[selected],
                &[],
            );
            assert_eq!(production, exhaustive, "preselected generic cost {cost}");
        }
    }

    #[test]
    fn flexible_source_search_matches_the_small_exhaustive_oracle() {
        let pack = CardPack::supported_playtest().expect("P32 supported cardpack");
        let (engine, subject) = build_engine(&pack, &[BIRDS; 5], 0).expect("P32 flexible fixture");
        let five_color = [
            ManaRequirement::Colored(Color::White, 1_i64.into()),
            ManaRequirement::Colored(Color::Blue, 1_i64.into()),
            ManaRequirement::Colored(Color::Black, 1_i64.into()),
            ManaRequirement::Colored(Color::Red, 1_i64.into()),
            ManaRequirement::Colored(Color::Green, 1_i64.into()),
        ];
        let production = engine.profiling_auto_pay_plan(PLAYER, subject, &five_color, &[]);
        let exhaustive =
            engine.profiling_exhaustive_auto_pay_plan(PLAYER, subject, &five_color, &[]);
        assert_eq!(production, exhaustive);
        assert_eq!(production.as_ref().map(Vec::len), Some(5));

        let red = [ManaRequirement::Colored(Color::Red, 1_i64.into())];
        let protected = engine
            .profiling_auto_pay_plan(PLAYER, subject, &red, &[])
            .expect("one-source flexible payment")[0]
            .source;
        let production = engine.profiling_auto_pay_plan(PLAYER, subject, &red, &[protected]);
        let exhaustive =
            engine.profiling_exhaustive_auto_pay_plan(PLAYER, subject, &red, &[protected]);
        assert_eq!(production, exhaustive);
        assert_ne!(
            production.expect("protected flexible payment")[0].source,
            protected
        );
    }

    #[test]
    fn sacrifice_and_costed_searches_match_the_small_exhaustive_oracle() {
        let pack = CardPack::supported_playtest().expect("P32 supported cardpack");
        let red_three = [ManaRequirement::Colored(Color::Red, 3_i64.into())];
        let (engine, subject) =
            build_engine(&pack, &[BLACK_LOTUS; 5], 0).expect("P32 sacrifice fixture");
        let production = engine.profiling_auto_pay_plan(PLAYER, subject, &red_three, &[]);
        let exhaustive =
            engine.profiling_exhaustive_auto_pay_plan(PLAYER, subject, &red_three, &[]);
        assert_eq!(production, exhaustive);
        assert_eq!(production.as_ref().map(Vec::len), Some(1));

        let red_one = [ManaRequirement::Colored(Color::Red, 1_i64.into())];
        let (engine, subject) =
            build_engine(&pack, &[CELESTIAL_PRISM; 5], 2).expect("P32 costed fixture");
        let production = engine.profiling_auto_pay_plan(PLAYER, subject, &red_one, &[]);
        let exhaustive = engine.profiling_exhaustive_auto_pay_plan(PLAYER, subject, &red_one, &[]);
        assert_eq!(production, exhaustive);
        assert_eq!(production.as_ref().map(Vec::len), Some(1));
    }
}
