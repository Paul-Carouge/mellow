//! Latency percentiles by sorting: runs hold at most a few million samples, so no histogram.

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone, Copy, Default)]
pub struct LatencySummary {
    pub count: usize,
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    pub p999: Duration,
    pub max: Duration,
}

impl LatencySummary {
    pub fn from_unsorted(mut latencies: Vec<Duration>) -> Self {
        if latencies.is_empty() {
            return Self::default();
        }
        latencies.sort_unstable();
        Self {
            count: latencies.len(),
            p50: nearest_rank_percentile(&latencies, 0.50),
            p95: nearest_rank_percentile(&latencies, 0.95),
            p99: nearest_rank_percentile(&latencies, 0.99),
            p999: nearest_rank_percentile(&latencies, 0.999),
            max: latencies[latencies.len() - 1],
        }
    }
}

/// Nearest-rank percentile of an ascending, non-empty slice.
fn nearest_rank_percentile(sorted: &[Duration], fraction: f64) -> Duration {
    let rank = (sorted.len() as f64 * fraction).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

pub fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1_000.0
}

impl fmt::Display for LatencySummary {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "n={} p50={:.2}ms p95={:.2}ms p99={:.2}ms p99.9={:.2}ms max={:.2}ms",
            self.count,
            milliseconds(self.p50),
            milliseconds(self.p95),
            milliseconds(self.p99),
            milliseconds(self.p999),
            milliseconds(self.max),
        )
    }
}

/// Counts of HTTP statuses (0 for a transport error), printed as `200=1234 429=3`.
#[derive(Debug, Default, Clone)]
pub struct StatusCounts(pub BTreeMap<u16, u64>);

impl StatusCounts {
    pub fn record(&mut self, status: u16) {
        *self.0.entry(status).or_default() += 1;
    }

    pub fn merge(&mut self, other: &Self) {
        for (status, count) in &other.0 {
            *self.0.entry(*status).or_default() += count;
        }
    }
}

impl fmt::Display for StatusCounts {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut is_first = true;
        for (status, count) in &self.0 {
            if !is_first {
                formatter.write_str(" ")?;
            }
            is_first = false;
            write!(formatter, "{status}={count}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rank_percentiles_of_one_to_a_hundred() {
        let latencies = (1..=100).rev().map(Duration::from_millis).collect();
        let summary = LatencySummary::from_unsorted(latencies);
        assert_eq!(summary.count, 100);
        assert_eq!(summary.p50, Duration::from_millis(50));
        assert_eq!(summary.p95, Duration::from_millis(95));
        assert_eq!(summary.p99, Duration::from_millis(99));
        assert_eq!(summary.p999, Duration::from_millis(100));
        assert_eq!(summary.max, Duration::from_millis(100));
    }

    #[test]
    fn a_single_sample_is_every_percentile() {
        let summary = LatencySummary::from_unsorted(vec![Duration::from_micros(7)]);
        assert_eq!(summary.p50, Duration::from_micros(7));
        assert_eq!(summary.p99, Duration::from_micros(7));
    }

    #[test]
    fn no_sample_gives_zeroes() {
        assert_eq!(LatencySummary::from_unsorted(Vec::new()).count, 0);
    }
}
