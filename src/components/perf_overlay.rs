use std::time::{Duration, Instant};

use gpui::{
    Context, IntoElement, ParentElement, Render, Styled, Window, WindowId, div,
    profiler::PresentTiming,
    profiler::journal::{
        ForegroundEvent, ForegroundJournalCollector, ForegroundJournalEntry, IntervalBoundary,
    },
    px, rgb, rgba,
};

use crate::store::perf_store::AppPerfStore;

const IDLE_GAP: Duration = Duration::from_millis(250);
const SLOW_FRAME: Duration = Duration::from_millis(33);

fn presentation(entry: ForegroundJournalEntry) -> Option<PresentTiming> {
    match entry {
        ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(presented)) => {
            Some(presented.presentation)
        }
        ForegroundJournalEntry::Event(ForegroundEvent::Present(present)) => Some(present),
        _ => None,
    }
}

#[derive(Default)]
struct FrameSample {
    frames: u64,
    intervals: u64,
    slow: u64,
    total: Duration,
    worst: Duration,
}

impl FrameSample {
    fn record(&mut self, gap: Option<Duration>) {
        self.frames += 1;
        if let Some(gap) = gap.filter(|gap| *gap <= IDLE_GAP) {
            self.record_interval(gap);
        }
    }

    fn record_interval(&mut self, gap: Duration) {
        self.intervals += 1;
        self.total += gap;
        self.worst = self.worst.max(gap);
        self.slow += u64::from(gap > SLOW_FRAME);
    }

    fn average_ms(&self) -> f64 {
        if self.intervals == 0 {
            0.0
        } else {
            self.total.as_secs_f64() * 1000.0 / self.intervals as f64
        }
    }
}

pub struct PerfOverlay {
    window_id: WindowId,
    collector: ForegroundJournalCollector,
    last_present: Option<Instant>,
    last_sample: Instant,
    sample: FrameSample,
    fps: f64,
    animation: FrameSample,
    draw: FrameSample,
    submit: FrameSample,
    lost: u64,
}

impl PerfOverlay {
    pub fn new(window_id: WindowId, cx: &mut Context<Self>) -> Self {
        let perf = cx.global::<AppPerfStore>().0.clone();
        // PerfStore already publishes once a second. Do not request an animation
        // frame: the overlay must not turn an idle window into a render loop.
        cx.observe(&perf, |this, _, cx| {
            this.sample();
            cx.notify();
        })
        .detach();
        Self {
            window_id,
            collector: cx.foreground_journal().collector(),
            last_present: None,
            last_sample: Instant::now(),
            sample: FrameSample::default(),
            fps: 0.0,
            animation: FrameSample::default(),
            draw: FrameSample::default(),
            submit: FrameSample::default(),
            lost: 0,
        }
    }

    fn sample(&mut self) {
        let now = Instant::now();
        let mut sample = FrameSample::default();
        let entries = self.collector.collect_unseen();
        self.lost = entries.lost;
        self.animation = FrameSample::default();
        self.draw = FrameSample::default();
        self.submit = FrameSample::default();
        for entry in entries.entries {
            if let ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(presented)) = entry
            {
                if presented.frame.window_id == self.window_id {
                    self.draw.record_interval(presented.frame.draw_duration());
                }
            }
            // GPUI emits a Presented boundary for a newly drawn frame, and a
            // Present event when an existing scene is submitted without a draw.
            // These are alternatives, not two records for the same submission.
            if matches!(entry, ForegroundJournalEntry::Discontinuity { .. }) {
                self.last_present = None;
            }
            if let Some(present) =
                presentation(entry).filter(|present| present.window_id == self.window_id)
            {
                let gap = self
                    .last_present
                    .map(|last| present.present_end.saturating_duration_since(last));
                sample.record(gap);
                self.submit.record_interval(present.present_duration());
                // GPUI marks intervals whose preceding frame requested another
                // animation frame while active. Do not discard long stalls.
                if let Some(interval) = present.animation_interval {
                    self.animation.record_interval(interval);
                }
                self.last_present = Some(present.present_end);
            }
        }
        self.fps = sample.frames as f64
            / now
                .duration_since(self.last_sample)
                .as_secs_f64()
                .max(0.001);
        self.last_sample = now;
        self.sample = sample;
        if crate::store::perf_store::capture::enabled() {
            crate::store::perf_store::capture::event(&format!(
                "overlay_sample fps={:.1} frames={} intervals={} average_ms={:.3} worst_ms={:.3} slow={} lost={} animation_intervals={} animation_avg_ms={:.3} animation_worst_ms={:.3} animation_slow={} draw_avg_ms={:.3} submit_avg_ms={:.3}",
                self.fps,
                self.sample.frames,
                self.sample.intervals,
                self.sample.average_ms(),
                self.sample.worst.as_secs_f64() * 1000.0,
                self.sample.slow,
                self.lost,
                self.animation.intervals,
                self.animation.average_ms(),
                self.animation.worst.as_secs_f64() * 1000.0,
                self.animation.slow,
                self.draw.average_ms(),
                self.submit.average_ms(),
            ));
        }
    }
}

fn fixed(stats: &serde_json::Value, key: &str, digits: usize) -> String {
    stats[key]
        .as_f64()
        .map_or_else(|| "–".into(), |value| format!("{value:.digits$}"))
}

impl Render for PerfOverlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stats = cx.global::<AppPerfStore>().0.read(cx).stats();
        let mut lines = vec![
            format!("Updates {:.0}/s", self.fps),
            if self.animation.intervals > 0 {
                format!(
                    "Anim   {:.0} FPS",
                    1000.0 / self.animation.average_ms().max(0.001)
                )
            } else {
                "Anim   idle / no active intervals".into()
            },
            if self.animation.intervals > 0 {
                format!(
                    "Frame  {:.1} ms avg, {:.0} worst",
                    self.animation.average_ms(),
                    self.animation.worst.as_secs_f64() * 1000.0
                )
            } else {
                "Frame  –".into()
            },
            format!(
                "Slow   {} animation intervals (>33 ms)",
                self.animation.slow
            ),
            format!(
                "Work   {:.1} ms draw, {:.1} submit",
                self.draw.average_ms(),
                self.submit.average_ms()
            ),
            format!(
                "CPU    {}%  app {}% of {} cores",
                fixed(&stats, "cpu", 0),
                fixed(&stats, "processCpu", 0),
                fixed(&stats, "cores", 0)
            ),
            format!(
                "Clock  {} MHz  load {}",
                fixed(&stats, "cpuMhz", 0),
                fixed(&stats, "load", 2)
            ),
            format!("Temp   {} °C", fixed(&stats, "temperature", 0)),
            format!(
                "RAM    app {} MB, {} / {} MB used",
                fixed(&stats, "processMemoryMb", 0),
                fixed(&stats, "usedMemoryMb", 0),
                fixed(&stats, "totalMemoryMb", 0)
            ),
        ];
        if self.lost > 0 {
            lines.push(format!("Trace  {} events lost (partial sample)", self.lost));
        }
        // Plain divs with no listeners, occlusion, or cursor do not insert a
        // GPUI hitbox, allowing mouse and touch input to reach the views below.
        div()
            .absolute()
            .top(px(12.0))
            .right(px(12.0))
            .rounded(px(8.0))
            .px(px(10.0))
            .py(px(8.0))
            .bg(rgba(0x000000b3))
            .text_color(rgb(0xffffff))
            .font_family("monospace")
            .text_size(px(14.0))
            .line_height(px(18.0))
            .flex()
            .flex_col()
            .children(lines.into_iter().map(|line| div().child(line)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newly_drawn_frames_and_represented_scenes_are_both_counted() {
        use gpui::profiler::{FrameTiming, journal::PresentedFrame};
        let now = Instant::now();
        let present = PresentTiming {
            window_id: WindowId::from(1),
            present_start: now,
            present_end: now,
            animation_interval: None,
        };
        let frame = FrameTiming {
            window_id: present.window_id,
            dirty_at: None,
            invalidations: 1,
            draw_start: now,
            draw_end: now,
            refresh_interval: None,
            signal_at: None,
            phases: Default::default(),
        };
        for entry in [
            ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(PresentedFrame {
                frame,
                presentation: present,
            })),
            ForegroundJournalEntry::Event(ForegroundEvent::Present(present)),
        ] {
            assert_eq!(presentation(entry).unwrap().present_end, now);
        }
        assert!(
            presentation(ForegroundJournalEntry::Event(ForegroundEvent::Draw(frame))).is_none()
        );
    }

    #[test]
    fn animation_stalls_are_not_filtered_as_idle() {
        let mut animation = FrameSample::default();
        animation.record_interval(Duration::from_millis(16));
        animation.record_interval(Duration::from_millis(1000));
        assert_eq!(animation.intervals, 2);
        assert_eq!(animation.average_ms(), 508.0);
        assert_eq!(animation.worst, Duration::from_secs(1));
        assert_eq!(animation.slow, 1);
    }

    #[test]
    fn idle_and_first_frames_do_not_dilute_the_average() {
        let mut sample = FrameSample::default();
        for gap in [
            None,
            Some(Duration::from_millis(1000)),
            Some(Duration::from_millis(16)),
            Some(Duration::from_millis(40)),
        ] {
            sample.record(gap);
        }
        assert_eq!(sample.frames, 4);
        assert_eq!(sample.intervals, 2);
        assert_eq!(sample.average_ms(), 28.0);
        assert_eq!(sample.worst, Duration::from_millis(40));
        assert_eq!(sample.slow, 1);
    }

    #[test]
    fn thresholds_are_strict_and_idle_only_samples_are_zero() {
        let mut sample = FrameSample::default();
        sample.record(Some(Duration::from_millis(251)));
        assert_eq!(sample.average_ms(), 0.0);
        assert_eq!(sample.worst, Duration::ZERO);
        sample.record(Some(SLOW_FRAME));
        assert_eq!(sample.slow, 0);
        sample.record(Some(IDLE_GAP));
        assert_eq!(sample.slow, 1);
    }
}
