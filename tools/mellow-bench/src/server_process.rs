//! CPU time and resident memory of the server process, read from `/proc/<pid>` (Linux only).

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};

const SAMPLE_INTERVAL: Duration = Duration::from_millis(100);
/// `CLK_TCK` on every Linux this tool runs on; `getconf` confirms it at start when available.
const DEFAULT_CLOCK_TICKS_PER_SECOND: u64 = 100;

#[derive(Debug, Clone)]
struct ProcessSample {
    user_ticks: u64,
    system_ticks: u64,
    resident_bytes: u64,
    /// Name and CPU ticks of each thread, by thread id.
    ticks_by_thread: HashMap<u32, (String, u64)>,
    kernel_counters: KernelCounters,
    taken_at: Instant,
}

/// Work the kernel did for the process: where CPU spent "in the kernel" goes.
#[derive(Debug, Clone, Copy, Default)]
pub struct KernelCounters {
    /// Page faults served without I/O: memory touched again after the allocator gave it back.
    pub minor_faults: u64,
    /// Voluntary and involuntary, summed over threads: each wake-up of a sleeping thread is one.
    pub context_switches: u64,
    /// `read`-like and `write`-like system calls (sockets and files), from `/proc/<pid>/io`.
    pub read_calls: u64,
    pub write_calls: u64,
}

impl KernelCounters {
    fn since(self, earlier: Self) -> Self {
        Self {
            minor_faults: self.minor_faults.saturating_sub(earlier.minor_faults),
            context_switches: self
                .context_switches
                .saturating_sub(earlier.context_switches),
            read_calls: self.read_calls.saturating_sub(earlier.read_calls),
            write_calls: self.write_calls.saturating_sub(earlier.write_calls),
        }
    }
}

/// Samples the server while a scenario runs, keeping the peak resident memory.
#[derive(Debug)]
pub struct ProcessWatch {
    process_id: u32,
    clock_ticks_per_second: u64,
    first_sample: ProcessSample,
    peak_resident_bytes: Arc<AtomicU64>,
    sampler: tokio::task::JoinHandle<()>,
}

#[derive(Debug, Clone)]
pub struct ProcessReport {
    pub wall_seconds: f64,
    pub cpu_seconds: f64,
    /// Kernel time: system calls and page faults (allocator trims, socket writes).
    pub system_cpu_seconds: f64,
    /// CPU seconds per thread name (`tokio-runtime-w`, `sqlx-sqlite-wor`...), the largest first.
    pub cpu_seconds_by_thread_name: Vec<(String, f64)>,
    pub kernel_counters: KernelCounters,
    pub resident_bytes_at_start: u64,
    pub resident_bytes_at_end: u64,
    pub peak_resident_bytes: u64,
}

impl ProcessReport {
    /// Average cores busy over the window (1.0 is one core fully used).
    pub fn cpu_cores(&self) -> f64 {
        self.cpu_seconds / self.wall_seconds
    }

    /// Server CPU per unit of work (request, frame), in microseconds.
    pub fn cpu_microseconds_per(&self, work_units: u64) -> f64 {
        if work_units == 0 {
            return 0.0;
        }
        self.cpu_seconds * 1e6 / work_units as f64
    }

    /// Kernel counters per unit of work, e.g. `faults=12.0 switches=30.1 reads=4.0 writes=2.0`.
    pub fn kernel_counters_per(&self, work_units: u64) -> String {
        let per_unit = |count: u64| count as f64 / work_units.max(1) as f64;
        format!(
            "faults={:.1} switches={:.1} reads={:.1} writes={:.1}",
            per_unit(self.kernel_counters.minor_faults),
            per_unit(self.kernel_counters.context_switches),
            per_unit(self.kernel_counters.read_calls),
            per_unit(self.kernel_counters.write_calls),
        )
    }
}

impl fmt::Display for ProcessReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "server cpu={:.2} cores ({:.2} s, {:.0} % in the kernel, over {:.1} s) rss start={:.1}MB end={:.1}MB peak={:.1}MB",
            self.cpu_cores(),
            self.cpu_seconds,
            100.0 * self.system_cpu_seconds / self.cpu_seconds.max(f64::EPSILON),
            self.wall_seconds,
            megabytes(self.resident_bytes_at_start),
            megabytes(self.resident_bytes_at_end),
            megabytes(self.peak_resident_bytes),
        )?;
        write!(formatter, "\n    server threads (cores):")?;
        for (name, seconds) in &self.cpu_seconds_by_thread_name {
            write!(formatter, " {name}={:.2}", seconds / self.wall_seconds)?;
        }
        Ok(())
    }
}

pub fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

impl ProcessWatch {
    /// Starts sampling `process_id` every 100 ms; `None` when no process is given.
    pub fn start(process_id: Option<u32>) -> Result<Option<Self>> {
        let Some(process_id) = process_id else {
            return Ok(None);
        };
        let clock_ticks_per_second = clock_ticks_per_second();
        let first_sample = sample(process_id)?;
        let peak_resident_bytes = Arc::new(AtomicU64::new(first_sample.resident_bytes));
        let peak_for_sampler = peak_resident_bytes.clone();
        let sampler = tokio::spawn(async move {
            let mut interval = tokio::time::interval(SAMPLE_INTERVAL);
            loop {
                interval.tick().await;
                // The process may exit mid-run; the report then holds what was seen.
                let Ok(current) = sample(process_id) else {
                    return;
                };
                peak_for_sampler.fetch_max(current.resident_bytes, Ordering::Relaxed);
            }
        });
        Ok(Some(Self {
            process_id,
            clock_ticks_per_second,
            first_sample,
            peak_resident_bytes,
            sampler,
        }))
    }

    pub fn finish(self) -> Result<ProcessReport> {
        self.sampler.abort();
        let last_sample = sample(self.process_id)?;
        let peak = self
            .peak_resident_bytes
            .load(Ordering::Relaxed)
            .max(last_sample.resident_bytes);
        let ticks_per_second = self.clock_ticks_per_second as f64;
        let mut ticks_by_thread_name: HashMap<&str, u64> = HashMap::new();
        for (thread_id, (name, ticks)) in &last_sample.ticks_by_thread {
            let ticks_at_start = self
                .first_sample
                .ticks_by_thread
                .get(thread_id)
                .map_or(0, |(_, ticks)| *ticks);
            *ticks_by_thread_name.entry(name.as_str()).or_default() +=
                ticks.saturating_sub(ticks_at_start);
        }
        let mut cpu_seconds_by_thread_name: Vec<(String, f64)> = ticks_by_thread_name
            .into_iter()
            .filter(|(_, ticks)| *ticks > 0)
            .map(|(name, ticks)| (name.to_owned(), ticks as f64 / ticks_per_second))
            .collect();
        cpu_seconds_by_thread_name.sort_by(|first, second| second.1.total_cmp(&first.1));
        let user_ticks = last_sample.user_ticks - self.first_sample.user_ticks;
        let system_ticks = last_sample.system_ticks - self.first_sample.system_ticks;
        Ok(ProcessReport {
            wall_seconds: last_sample
                .taken_at
                .duration_since(self.first_sample.taken_at)
                .as_secs_f64(),
            cpu_seconds: (user_ticks + system_ticks) as f64 / ticks_per_second,
            system_cpu_seconds: system_ticks as f64 / ticks_per_second,
            cpu_seconds_by_thread_name,
            kernel_counters: last_sample
                .kernel_counters
                .since(self.first_sample.kernel_counters),
            resident_bytes_at_start: self.first_sample.resident_bytes,
            resident_bytes_at_end: last_sample.resident_bytes,
            peak_resident_bytes: peak,
        })
    }
}

fn sample(process_id: u32) -> Result<ProcessSample> {
    let stat = std::fs::read_to_string(format!("/proc/{process_id}/stat"))
        .with_context(|| format!("cannot read /proc/{process_id}/stat (Linux only)"))?;
    let status = std::fs::read_to_string(format!("/proc/{process_id}/status"))
        .with_context(|| format!("cannot read /proc/{process_id}/status"))?;
    let (user_ticks, system_ticks) = user_and_system_ticks(&stat)?;
    Ok(ProcessSample {
        user_ticks,
        system_ticks,
        resident_bytes: resident_kilobytes(&status)? * 1024,
        ticks_by_thread: ticks_by_thread(process_id),
        kernel_counters: kernel_counters(process_id, &stat),
        taken_at: Instant::now(),
    })
}

fn kernel_counters(process_id: u32, stat: &str) -> KernelCounters {
    // Field 10 of proc_pid_stat(5), the 8th after the command name.
    let minor_faults = stat
        .rfind(')')
        .and_then(|end| stat[end + 1..].split_whitespace().nth(7))
        .and_then(|value| value.parse().ok())
        .unwrap_or(0);
    let io = std::fs::read_to_string(format!("/proc/{process_id}/io")).unwrap_or_default();
    let io_field = |name: &str| {
        io.lines()
            .find_map(|line| line.strip_prefix(name))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0)
    };
    let context_switches =
        std::fs::read_dir(format!("/proc/{process_id}/task")).map_or(0, |threads| {
            threads
                .filter_map(|thread| {
                    let path = thread.ok()?.path().join("status");
                    let status = std::fs::read_to_string(path).ok()?;
                    Some(
                        status
                            .lines()
                            .filter(|line| line.contains("ctxt_switches:"))
                            .filter_map(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
                            .sum::<u64>(),
                    )
                })
                .sum()
        });
    KernelCounters {
        minor_faults,
        context_switches,
        read_calls: io_field("syscr:"),
        write_calls: io_field("syscw:"),
    }
}

/// Each thread's name (as the kernel keeps it, 15 bytes) and CPU ticks; a thread that exits
/// between the listing and its read is left out.
fn ticks_by_thread(process_id: u32) -> HashMap<u32, (String, u64)> {
    let Ok(threads) = std::fs::read_dir(format!("/proc/{process_id}/task")) else {
        return HashMap::new();
    };
    threads
        .filter_map(|thread| {
            let thread_id: u32 = thread.ok()?.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(format!("/proc/{process_id}/task/{thread_id}/stat"))
                .ok()?;
            let name = stat.get(stat.find('(')? + 1..stat.rfind(')')?)?;
            // `sqlx-sqlite-worker-3` and its siblings count as one.
            let name = name
                .trim_end_matches(|character: char| character.is_ascii_digit() || character == '-');
            let (user, system) = user_and_system_ticks(&stat).ok()?;
            Some((thread_id, (name.to_owned(), user + system)))
        })
        .collect()
}

/// `utime` and `stime` (fields 14 and 15 of `proc_pid_stat(5)`), read after the command name,
/// which may itself hold spaces or parentheses.
fn user_and_system_ticks(stat: &str) -> Result<(u64, u64)> {
    let after_command = stat
        .rfind(')')
        .map(|end| &stat[end + 1..])
        .context("malformed /proc stat")?;
    // Field 3 (state) is the first one after the command name.
    let fields: Vec<&str> = after_command.split_whitespace().collect();
    let [user_ticks, system_ticks] = [fields.get(11), fields.get(12)]
        .map(|field| field.and_then(|value| value.parse::<u64>().ok()));
    match (user_ticks, system_ticks) {
        (Some(user), Some(system)) => Ok((user, system)),
        _ => bail!("malformed /proc stat: no utime and stime"),
    }
}

fn resident_kilobytes(status: &str) -> Result<u64> {
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.split_whitespace().next())
        .and_then(|kilobytes| kilobytes.parse().ok())
        .context("no VmRSS in /proc status")
}

fn clock_ticks_per_second() -> u64 {
    std::process::Command::new("getconf")
        .arg("CLK_TCK")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .and_then(|text| text.trim().parse().ok())
        .unwrap_or(DEFAULT_CLOCK_TICKS_PER_SECOND)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_ticks_are_read_after_a_command_name_with_spaces() {
        let stat = "4242 (mellow server) S 1 4242 4242 0 -1 4194560 100 0 0 0 1500 250 0 0 20 0 9";
        assert_eq!(user_and_system_ticks(stat).unwrap(), (1_500, 250));
    }

    #[test]
    fn resident_memory_comes_from_vm_rss() {
        let status = "Name:\tmellow-server\nVmPeak:\t  900 kB\nVmRSS:\t   23456 kB\nThreads:\t20\n";
        assert_eq!(resident_kilobytes(status).unwrap(), 23_456);
    }
}
