//! Opt-in performance probe (`--features perf-probe`): start-up milestones and GPUI's foreground
//! journal (every drawn and presented frame with its phases, input dispatches, actions, slow views
//! and foreground task polls) written as JSON lines to the file `MELLOW_PERF_PROBE` names.
//! Without the feature every function here is empty; without the variable nothing is recorded.
//! The scripts in `tools/perf/desktop` read the file.

#[cfg(feature = "perf-probe")]
pub use enabled::{milestone, start};

/// Records the first time `_name` is reached (later calls are ignored).
#[cfg(not(feature = "perf-probe"))]
#[inline(always)]
pub fn milestone(_name: &'static str) {}

/// Starts draining GPUI's foreground journal.
#[cfg(not(feature = "perf-probe"))]
#[inline(always)]
pub fn start(_cx: &mut gpui::App) {}

#[cfg(feature = "perf-probe")]
mod enabled {
    use std::collections::HashSet;
    use std::fs::File;
    use std::io::{BufWriter, Write as _};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

    use gpui::profiler::journal::{ForegroundEvent, ForegroundJournalEntry, IntervalBoundary};

    /// How often the journal is drained: on its own thread, so the main thread never wakes for it.
    const DRAIN_INTERVAL: Duration = Duration::from_millis(100);

    struct Probe {
        origin: Instant,
        output: Mutex<(BufWriter<File>, HashSet<&'static str>)>,
    }

    static PROBE: OnceLock<Option<Probe>> = OnceLock::new();

    /// The probe, opened on first use; `None` without `MELLOW_PERF_PROBE`. Times in the file are
    /// milliseconds since that first use, which `main` makes its first line.
    fn probe() -> Option<&'static Probe> {
        PROBE
            .get_or_init(|| {
                let path = std::env::var_os("MELLOW_PERF_PROBE")?;
                let origin = Instant::now();
                let unix_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0.0, |since| since.as_secs_f64() * 1000.0);
                let mut file = BufWriter::new(File::create(path).ok()?);
                writeln!(
                    file,
                    r#"{{"t":"origin","unix_ms":{unix_ms:.3},"pid":{}}}"#,
                    std::process::id()
                )
                .ok()?;
                Some(Probe {
                    origin,
                    output: Mutex::new((file, HashSet::new())),
                })
            })
            .as_ref()
    }

    fn ms(probe: &Probe, at: Instant) -> f64 {
        // Before the origin (a task spawned earlier) reads as a negative time.
        match at.checked_duration_since(probe.origin) {
            Some(after) => after.as_secs_f64() * 1000.0,
            None => -(probe.origin.duration_since(at).as_secs_f64() * 1000.0),
        }
    }

    fn duration_ms(duration: Duration) -> f64 {
        duration.as_secs_f64() * 1000.0
    }

    pub fn milestone(name: &'static str) {
        let Some(probe) = probe() else { return };
        let at = ms(probe, Instant::now());
        let Ok(mut output) = probe.output.lock() else {
            return;
        };
        let (file, reached) = &mut *output;
        if reached.insert(name) {
            let _ = writeln!(file, r#"{{"t":"mark","name":"{name}","at":{at:.3}}}"#);
            let _ = file.flush();
        }
    }

    pub fn start(cx: &mut gpui::App) {
        let Some(probe) = probe() else { return };
        // Without tracing, frames carry no `dirty_at` (their first invalidation).
        gpui::profiler::set_trace_enabled(true);
        let mut collector = cx.foreground_journal().collector();
        let spawned = std::thread::Builder::new()
            .name("perf-probe".to_owned())
            .spawn(move || {
                loop {
                    std::thread::sleep(DRAIN_INTERVAL);
                    let drained = collector.collect_unseen();
                    if drained.entries.is_empty() {
                        continue;
                    }
                    let Ok(mut output) = probe.output.lock() else {
                        return;
                    };
                    let file = &mut output.0;
                    // Frame callbacks that drew nothing come at the display's rate: counted, not
                    // listed.
                    let (mut signals, mut skips) = (0_u64, 0_u64);
                    for entry in &drained.entries {
                        match entry {
                            ForegroundJournalEntry::PlatformSignal(_) => signals += 1,
                            ForegroundJournalEntry::Boundary(IntervalBoundary::FrameSkipped(_)) => {
                                skips += 1;
                            }
                            _ => {
                                if let Some(line) = line_of(probe, entry) {
                                    let _ = writeln!(file, "{line}");
                                }
                            }
                        }
                    }
                    if signals + skips > 0 {
                        let now = ms(probe, Instant::now());
                        let _ = writeln!(
                            file,
                            r#"{{"t":"callbacks","at":{now:.3},"signals":{signals},"skips":{skips}}}"#
                        );
                    }
                    let _ = file.flush();
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "the performance probe could not start");
        }
    }

    fn line_of(probe: &Probe, entry: &ForegroundJournalEntry) -> Option<String> {
        let at = |instant| ms(probe, instant);
        Some(match entry {
            ForegroundJournalEntry::Event(ForegroundEvent::Draw(frame)) => format!(
                r#"{{"t":"draw","at":{:.3},"dur":{:.3},"layout":{:.3},"prepaint":{:.3},"paint":{:.3},"inv":{},"dirty":{},"refresh":{}}}"#,
                at(frame.draw_start),
                duration_ms(frame.draw_duration()),
                duration_ms(frame.phases.request_layout),
                duration_ms(frame.phases.prepaint),
                duration_ms(frame.phases.paint),
                frame.invalidations,
                frame
                    .dirty_at
                    .map_or("null".to_owned(), |dirty| format!("{:.3}", at(dirty))),
                frame
                    .refresh_interval
                    .map_or("null".to_owned(), |interval| format!(
                        "{:.3}",
                        duration_ms(interval)
                    )),
            ),
            ForegroundJournalEntry::Event(ForegroundEvent::Input(input)) => format!(
                r#"{{"t":"input","kind":"{}","at":{:.3},"dur":{:.3},"inv":{}}}"#,
                input.kind,
                at(input.start),
                duration_ms(input.end.duration_since(input.start)),
                input.caused_invalidation
            ),
            ForegroundJournalEntry::Event(ForegroundEvent::Action(action)) => format!(
                r#"{{"t":"action","name":"{}","at":{:.3},"dur":{:.3}}}"#,
                action.name,
                at(action.start),
                duration_ms(action.end.duration_since(action.start))
            ),
            ForegroundJournalEntry::Event(ForegroundEvent::View(view)) => format!(
                r#"{{"t":"view","name":"{}","phase":"{}","at":{:.3},"self":{:.3}}}"#,
                view.name,
                view.phase.as_str(),
                at(view.start),
                duration_ms(view.self_duration)
            ),
            ForegroundJournalEntry::Event(ForegroundEvent::TaskPoll(task)) => format!(
                r#"{{"t":"task","at":{:.3},"dur":{:.3},"loc":"{}:{}"}}"#,
                at(task.start),
                duration_ms(task.poll_duration()),
                task.location.file().replace('\\', "/"),
                task.location.line()
            ),
            ForegroundJournalEntry::Event(ForegroundEvent::SmallPolls(polls)) => format!(
                r#"{{"t":"small_polls","at":{:.3},"n":{},"total":{:.3}}}"#,
                at(polls.since),
                polls.summary.count,
                duration_ms(polls.summary.total)
            ),
            ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(presented)) => format!(
                r#"{{"t":"present","at":{:.3},"draw_at":{:.3},"present_dur":{:.3}}}"#,
                at(presented.presentation.present_end),
                at(presented.frame.draw_start),
                duration_ms(presented.presentation.present_duration())
            ),
            ForegroundJournalEntry::Discontinuity { lost } => {
                format!(r#"{{"t":"lost","n":{lost}}}"#)
            }
            ForegroundJournalEntry::Event(ForegroundEvent::Present(_))
            | ForegroundJournalEntry::Boundary(_)
            | ForegroundJournalEntry::FrameState(_)
            | ForegroundJournalEntry::PlatformSignal(_)
            | ForegroundJournalEntry::ReentrantFrameSkipped { .. } => return None,
        })
    }
}
