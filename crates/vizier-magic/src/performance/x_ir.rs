use std::hint::black_box;
use std::time::Instant;

use serde::Serialize;

use super::p32::{MOUNTAIN, SUPPORTED_CARDPACK, build_engine};
use super::stats::{DurationSummary, summarize};
use super::{PerformanceConfig, PerformanceError, workload_error};
use crate::CardPack;
use crate::game::profiling;

#[derive(Debug, Serialize)]
pub struct CustomIrReport {
    bounded_items: usize,
    verified_worst_case_work: u64,
    verified_register_count: usize,
    verified_continuation_count: usize,
    emitted_effects: usize,
    over_limit_rejected: bool,
    samples: usize,
    evaluation: DurationSummary,
    counters: crate::state::profile::TransitionCounts,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
pub struct CustomIrAllocationReport {
    bounded_items: usize,
    allocation: super::allocation::AllocationReport,
}

pub(super) fn run(config: &PerformanceConfig) -> Result<CustomIrReport, PerformanceError> {
    let pack = load_pack()?;
    let (engine, _) = build_engine(&pack, &[MOUNTAIN], 0)?;
    let probe = profiling::verified_limit_ir_probe(&engine).map_err(workload_error)?;
    let shape = profiling::verified_limit_ir_shape(&probe);
    if !profiling::verified_limit_ir_rejects_oversize(&engine, &probe) {
        return Err(workload_error(
            "verified-limit IR accepted an oversized collection",
        ));
    }
    let warm_input = profiling::prepare_verified_limit_ir_input(&probe);
    let expected_effects = profiling::evaluate_verified_limit_ir(&engine, &probe, warm_input)
        .map_err(workload_error)?;

    crate::state::profile::begin_transition_counts();
    let mut timings = Vec::with_capacity(config.query_samples);
    for _ in 0..config.query_samples {
        let input = profiling::prepare_verified_limit_ir_input(&probe);
        let started = Instant::now();
        let effects = profiling::evaluate_verified_limit_ir(&engine, &probe, input)
            .map_err(workload_error)?;
        timings.push(started.elapsed());
        if effects != expected_effects {
            return Err(workload_error(
                "verified-limit IR evaluation is nondeterministic",
            ));
        }
        black_box(effects);
    }
    let counters = crate::state::profile::finish_transition_counts();
    if super::diagnostic_counts_enabled() && counters.programs_verified_during_evaluation != 0 {
        return Err(workload_error(
            "verified-limit IR repeated program verification",
        ));
    }
    Ok(CustomIrReport {
        bounded_items: shape.bounded_items,
        verified_worst_case_work: shape.worst_case_work,
        verified_register_count: shape.register_count,
        verified_continuation_count: shape.continuation_count,
        emitted_effects: expected_effects,
        over_limit_rejected: true,
        samples: config.query_samples,
        evaluation: summarize(timings),
        counters,
    })
}

#[cfg(feature = "allocation-profiling")]
pub(super) fn measure_allocations(
    enforce_budgets: bool,
) -> Result<CustomIrAllocationReport, PerformanceError> {
    let pack = load_pack()?;
    let (engine, _) = build_engine(&pack, &[MOUNTAIN], 0)?;
    let probe = profiling::verified_limit_ir_probe(&engine).map_err(workload_error)?;
    let shape = profiling::verified_limit_ir_shape(&probe);
    let window = super::allocation::AllocationWindow::begin()
        .map_err(|error| workload_error(format!("custom-IR allocation window: {error}")))?;
    let input = profiling::prepare_verified_limit_ir_input(&probe);
    let effects =
        profiling::evaluate_verified_limit_ir(&engine, &probe, input).map_err(workload_error)?;
    black_box(effects);
    let retained = window.checkpoint();
    let teardown = window.finish();
    let allocation = super::allocation::AllocationReport::from_checkpoints(retained, teardown);
    if allocation.teardown_residue_bytes() != 0 || allocation.preexisting_bytes_released() != 0 {
        return Err(workload_error(format!(
            "custom-IR allocation window is unbalanced: {allocation:?}"
        )));
    }
    if enforce_budgets && allocation.peak_live_bytes() > 4 * 1024 * 1024 {
        return Err(workload_error(format!(
            "custom-IR peak {} bytes exceeds 4 MiB",
            allocation.peak_live_bytes()
        )));
    }
    Ok(CustomIrAllocationReport {
        bounded_items: shape.bounded_items,
        allocation,
    })
}

fn load_pack() -> Result<CardPack, PerformanceError> {
    CardPack::from_artifact(SUPPORTED_CARDPACK)
        .map_err(|error| workload_error(format!("custom-IR cardpack: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_limit_program_executes_without_reverification() {
        let report = run(&PerformanceConfig {
            query_samples: 1,
            ..PerformanceConfig::default()
        })
        .expect("custom-IR report");
        assert!(report.over_limit_rejected);
        assert!(report.verified_worst_case_work > 0);
        assert_eq!(report.counters.programs_verified_during_evaluation, 0);
    }
}
