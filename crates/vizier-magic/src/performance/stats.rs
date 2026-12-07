use std::time::Duration;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub(super) struct DurationSummary {
    pub(super) samples: usize,
    minimum_ns: u128,
    pub(super) p50_ns: u128,
    pub(super) p95_ns: u128,
    pub(super) p99_ns: u128,
    maximum_ns: u128,
    median_absolute_deviation_ns: u128,
}

pub(super) fn summarize(mut samples: Vec<Duration>) -> DurationSummary {
    assert!(!samples.is_empty(), "duration summary needs samples");
    samples.sort_unstable();
    let p50 = percentile(&samples, 50);
    let mut deviations = samples
        .iter()
        .map(|sample| sample.abs_diff(p50))
        .collect::<Vec<_>>();
    deviations.sort_unstable();
    DurationSummary {
        samples: samples.len(),
        minimum_ns: samples[0].as_nanos(),
        p50_ns: p50.as_nanos(),
        p95_ns: percentile(&samples, 95).as_nanos(),
        p99_ns: percentile(&samples, 99).as_nanos(),
        maximum_ns: samples[samples.len() - 1].as_nanos(),
        median_absolute_deviation_ns: percentile(&deviations, 50).as_nanos(),
    }
}

fn percentile(samples: &[Duration], percent: usize) -> Duration {
    let index = samples.len().saturating_mul(percent).div_ceil(100) - 1;
    samples[index]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_nearest_rank_percentiles() {
        let summary = summarize((1..=100).map(Duration::from_nanos).collect());
        assert_eq!(summary.p50_ns, 50);
        assert_eq!(summary.p95_ns, 95);
        assert_eq!(summary.p99_ns, 99);
    }
}
