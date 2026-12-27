//! Where the song is, between the few times that Windows says so.
//!
//! Players report their position rarely: Chrome does so only when something
//! changes, sometimes a minute apart. In between the clock runs on by itself. It
//! has to notice everything that would make that wrong:
//!
//! * A pause or a resume often comes *before* the new position. The old position
//!   is then as old as the pause, and must not be counted from.
//! * The names of a new song can come before its position. The old position
//!   belongs to the old song.
//! * While it loads, a player says "playing" with a speed of 0.
//! * Some players only know whole seconds.
//!
//! Times are plain seconds of a clock that never jumps, so all of it can be tested.

/// What a player said, all at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    /// Seconds into the song, true at `at`.
    pub position: f64,
    /// When that was. `None` if the player did not say.
    pub at: Option<f64>,
    /// The date of the player itself, in any unit. Two reports with the same position
    /// and mark are one report, and a smaller mark is an older one.
    pub mark: i64,
    pub playing: bool,
    /// 1 is normal speed, 0 means that it waits for data.
    pub rate: f64,
    /// Seconds; 0 if unknown.
    pub duration: f64,
}

/// How sure the clock is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Trust {
    /// Nothing was said about this song yet; it runs from when the song came.
    #[default]
    Guess,
    /// The player only knows whole seconds, so this can be off by half of one.
    Coarse,
    Good,
}

/// Further apart than this is a jump in the song, and nothing to smooth.
const JUMP: f64 = 0.35;
/// Smaller differences are only noise of the measurement.
const NOISE: f64 = 0.015;
/// How quickly a small difference is worked off, in seconds.
const SETTLE: f64 = 0.4;
/// The position of a new song can come this long before its name.
const EARLY: f64 = 3.0;
/// Looking at the clock less often than this means that the PC was asleep.
const ASLEEP: f64 = 15.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    /// The song was at `from` when the time was `since`.
    from: f64,
    since: f64,
    /// Seconds of song per second. 0 while nothing moves.
    speed: f64,
    /// What is still shown too much (or too little), and worked off from `since` on.
    extra: f64,
    duration: f64,
    trust: Trust,
    /// The last position a player gave, to see whether the next one is news.
    last: Option<(f64, i64)>,
    /// When it came.
    heard: f64,
    /// Every position so far was a whole number, and not 0.
    whole: bool,
    /// Between these lies the difference of song and clock, for whole seconds.
    room: Option<(f64, f64)>,
    looked: f64,
}

impl Clock {
    /// Seconds into the song at `now`. Never negative, never past the end.
    pub fn position(&self, now: f64) -> f64 {
        let gone = (now - self.since).max(0.0);
        let position = self.from + gone * self.speed + self.extra * (-gone / SETTLE).exp();
        let position = position.max(0.0);
        if self.duration > 0.0 { position.min(self.duration) } else { position }
    }

    /// Whether the song moves. False while it loads, too.
    pub fn runs(&self) -> bool {
        self.speed > 0.0
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    pub fn trust(&self) -> Trust {
        self.trust
    }

    fn set(&mut self, position: f64, now: f64) {
        (self.from, self.since, self.extra) = (position, now, 0.0);
    }

    /// Goes to `position`, softly if it is near. What is shown never jumps for a
    /// few milliseconds, and never runs backwards for them.
    fn steer(&mut self, position: f64, now: f64) {
        let off = self.position(now) - position;
        self.set(position, now);
        if self.speed > 0.0 && off.abs() < JUMP * self.speed.min(1.0) {
            if off.abs() < NOISE {
                self.from += off;
            } else {
                self.extra = off;
            }
        }
    }

    /// Another song. What is known about the position belonged to the old one,
    /// unless it came a moment ago and is a beginning.
    pub fn new_song(&mut self, report: &Report, now: f64) {
        let fresh = Some((report.position, report.mark)) != self.last;
        let early = self.last.is_some_and(|(position, _)| position < EARLY) && now - self.heard < EARLY;
        let (last, heard) = (self.last, self.heard);
        *self = Self { looked: now, duration: report.duration.max(0.0), ..Self::default() };
        self.speed = speed(report);
        if fresh || early {
            self.take(report, now);
        } else {
            (self.last, self.heard) = (last, heard);
            self.set(0.0, now);
        }
    }

    /// The same song goes on.
    pub fn report(&mut self, report: &Report, now: f64) {
        self.wake(now);
        if report.duration > 0.0 {
            self.duration = report.duration;
        }
        // Faster, slower, paused: from here on. The position so far stays true.
        let speed = speed(report);
        if speed != self.speed {
            let here = self.position(now);
            self.set(here, now);
            self.speed = speed;
            self.room = None;
        }
        let known = Some((report.position, report.mark)) == self.last;
        // The same position with a new date says nothing: a song that plays has moved.
        // Only the very beginning can come twice.
        let stuck = self.last.is_some_and(|(position, _)| position == report.position)
            && speed > 0.0
            && report.position > 0.0
            && !self.whole;
        // Reports can overtake each other.
        let late = self.last.is_some_and(|(_, mark)| report.mark < mark);
        if !known && !stuck && !late {
            self.take(report, now);
        }
    }

    /// Uses a position that is news.
    fn take(&mut self, report: &Report, now: f64) {
        // Without a date, or with one that cannot be true, it is from right now.
        let at = report.at.filter(|at| (0.0..6.0 * 3600.0).contains(&(now - at)));
        let moved = at.map_or(0.0, |at| (now - at) * speed(report));
        let position = report.position.max(0.0) + moved;
        let first = self.last.is_none();
        (self.last, self.heard) = (Some((report.position, report.mark)), now);

        let whole = report.position > 0.0 && report.position.fract().abs() < 1e-6;
        self.whole = whole && (first || self.whole || self.trust == Trust::Guess);
        if !self.whole {
            self.room = None;
            self.trust = Trust::Good;
            return self.steer(position, now);
        }
        // Whole seconds are cut off, so the song is up to a second further. Each report
        // says between which limits it is; together they get narrower.
        self.trust = Trust::Coarse;
        let gone = now * self.speed;
        let (low, high) = (position - gone, position + 1.0 - gone);
        let shown = self.position(now) - gone;
        let (low, high) = match self.room {
            Some((a, b)) if low.max(a) < high.min(b) => (low.max(a), high.min(b)),
            _ => (low, high),
        };
        self.room = Some((low, high));
        let best = if first || !(low..=high).contains(&shown) { (low + high) / 2.0 } else { shown };
        self.steer(best + gone, now);
    }

    /// Call it every few seconds. While the PC slept, no music played.
    pub fn wake(&mut self, now: f64) {
        let gap = now - self.looked;
        if self.looked > 0.0 && gap > ASLEEP && self.speed > 0.0 {
            let before = self.position(self.looked);
            self.set(before, now);
            self.trust = Trust::Guess;
            self.room = None;
        }
        self.looked = now;
    }
}

fn speed(report: &Report) -> f64 {
    if report.playing && report.rate.is_finite() { report.rate.clamp(0.0, 16.0) } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(position: f64, at: f64, playing: bool) -> Report {
        Report { position, at: Some(at), mark: (at * 1000.0) as i64, playing, rate: 1.0, duration: 200.0 }
    }

    fn started(position: f64, at: f64) -> Clock {
        let mut clock = Clock::default();
        clock.new_song(&said(position, at, true), at);
        clock
    }

    /// MOCHI looks every two seconds while music plays.
    fn looks(clock: &mut Clock, from: f64, to: f64) {
        let mut now = from;
        while now < to {
            clock.wake(now);
            now += 2.0;
        }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn it_runs_on_between_reports_and_stops_at_the_end() {
        let clock = started(4.5, 100.0);
        assert!(near(clock.position(100.0), 4.5) && near(clock.position(107.5), 12.0));
        assert_eq!((clock.position(900.0), clock.trust()), (200.0, Trust::Good));
        // The past is not asked for, but must not break anything.
        assert_eq!(clock.position(0.0), 4.5);
    }

    #[test]
    fn a_report_that_is_old_when_it_comes_counts_from_its_own_time() {
        let mut clock = Clock::default();
        clock.new_song(&said(10.5, 100.0, true), 103.0);
        assert!(near(clock.position(103.0), 13.5));
    }

    /// Many players say "paused" and "playing" first and the position later, or never.
    #[test]
    fn a_pause_holds_the_song_and_is_not_added_when_it_goes_on() {
        let mut clock = started(10.5, 100.0);
        clock.report(&said(10.5, 100.0, false), 106.0);
        assert!(near(clock.position(106.0), 16.5) && near(clock.position(166.0), 16.5));
        assert!(!clock.runs());
        clock.report(&said(10.5, 100.0, false), 150.0);
        clock.report(&said(10.5, 100.0, true), 166.0);
        assert!(near(clock.position(166.0), 16.5), "{}", clock.position(166.0));
        assert!(near(clock.position(170.0), 20.5));
        // The position that comes at last is taken over.
        clock.report(&said(16.6, 166.0, true), 170.0);
        assert!((clock.position(180.0) - 30.6).abs() < 0.001);
    }

    #[test]
    fn jumps_are_followed_at_once_in_both_directions() {
        let mut clock = started(10.5, 100.0);
        for (to, at) in [(60.2, 105.0), (20.3, 110.0), (21.4, 110.2)] {
            clock.report(&said(to, at, true), at);
            assert!(near(clock.position(at), to));
        }
        // Also while it is paused. The same report with a slightly other date is no news.
        clock.report(&Report { at: Some(110.205), ..said(21.4, 110.2, false) }, 112.0);
        assert!(near(clock.position(120.0), 23.2));
        clock.report(&said(90.3, 113.0, false), 113.0);
        assert!(near(clock.position(140.0), 90.3));
    }

    #[test]
    fn small_differences_are_worked_off_without_a_jump_or_a_step_back() {
        for off in [-0.3, -0.05, 0.05, 0.3] {
            let mut clock = started(10.5, 100.0);
            let mut before = clock.position(110.0);
            clock.report(&said(20.5 + off, 110.0, true), 110.0);
            for step in 0..300 {
                let now = 110.0 + f64::from(step) / 100.0;
                let here = clock.position(now);
                assert!(here >= before && here - before < 0.03, "{off} at {step}: {before} {here}");
                before = here;
            }
            assert!((clock.position(113.0) - (23.5 + off)).abs() < 0.001, "{off}");
        }
    }

    #[test]
    fn a_new_song_does_not_take_over_the_position_of_the_old_one() {
        let mut clock = started(180.5, 100.0);
        // The names come first, with the old position.
        clock.new_song(&said(180.5, 100.0, true), 110.0);
        assert!(near(clock.position(110.0), 0.0) && near(clock.position(112.0), 2.0));
        assert_eq!(clock.trust(), Trust::Guess);
        clock.report(&said(180.5, 100.0, true), 111.0);
        assert!(near(clock.position(112.0), 2.0));
        clock.report(&said(1.9, 112.0, true), 112.0);
        assert!((clock.position(115.0) - 4.9).abs() < 0.001);
        assert_eq!(clock.trust(), Trust::Good);
    }

    #[test]
    fn a_position_that_comes_just_before_the_name_is_kept() {
        let mut clock = started(180.5, 100.0);
        clock.report(&said(0.0, 110.0, true), 110.0);
        clock.new_song(&said(0.0, 110.0, true), 110.5);
        assert!(near(clock.position(112.0), 2.0));
    }

    /// Recorded from Chrome on 27 December 2026, between two songs.
    #[test]
    fn a_player_that_loads_does_not_run_on() {
        let base = 1000.0;
        let say = |position, at: f64, rate, duration| Report {
            position,
            at: Some(base + at),
            mark: (at * 1000.0) as i64,
            playing: true,
            rate,
            duration,
        };
        let mut clock = Clock::default();
        clock.new_song(&say(82.336, 195.777, 1.0, 124.6), base + 195.784);
        looks(&mut clock, base + 196.0, base + 237.0);
        clock.report(&say(124.445, 237.903, 1.0, 124.6), base + 237.908);
        clock.report(&say(124.445, 237.903, 0.0, 124.6), base + 237.909);
        clock.new_song(&say(0.0, 238.004, 0.0, 182.4), base + 238.008);
        // It said "playing" all the time, but nothing was heard.
        assert!(near(clock.position(base + 240.0), 0.0) && !clock.runs());
        clock.report(&say(0.018, 238.063, 1.0, 182.4), base + 238.066);
        clock.report(&say(0.018, 238.063, 1.0, 182.4), base + 239.171);
        clock.report(&say(3.176, 241.232, 1.0, 182.4), base + 241.235);
        assert!((clock.position(base + 245.0) - 6.944).abs() < 0.02, "{}", clock.position(base + 245.0));
    }

    #[test]
    fn faster_and_slower_songs_are_followed() {
        let mut clock = started(10.5, 100.0);
        clock.report(&Report { rate: 1.5, ..said(10.5, 100.0, true) }, 110.0);
        assert!(near(clock.position(110.0), 20.5) && near(clock.position(114.0), 26.5));
        clock.report(&Report { rate: f64::NAN, ..said(10.5, 100.0, true) }, 114.0);
        assert!(near(clock.position(120.0), 26.5));
    }

    #[test]
    fn whole_seconds_are_narrowed_down_and_do_not_twitch() {
        // The song started at 100.0; the player tells full seconds at odd moments.
        let mut clock = Clock::default();
        let truth = |now: f64| now - 100.0;
        let mut now = 107.62;
        clock.new_song(&said(truth(now).floor(), now, true), now);
        assert_eq!(clock.trust(), Trust::Coarse);
        assert!((clock.position(now) - truth(now)).abs() <= 0.5);
        let mut before = clock.position(now);
        for step in 1..40 {
            now += 1.37;
            clock.report(&said(truth(now).floor(), now, true), now);
            let here = clock.position(now);
            assert!((here - before - 1.37).abs() < 0.5, "{step}");
            before = here;
        }
        assert!((clock.position(now + 2.0) - truth(now + 2.0)).abs() < 0.12, "{}", clock.position(now));
    }

    #[test]
    fn reports_without_news_or_out_of_order_change_nothing() {
        let mut clock = started(10.25, 100.0);
        // The same position with a new date, while it plays.
        clock.report(&said(10.25, 104.0, true), 104.0);
        assert!(near(clock.position(104.0), 14.25));
        clock.report(&said(30.5, 114.0, true), 114.0);
        clock.report(&said(12.5, 102.0, true), 114.1);
        assert!(near(clock.position(115.0), 31.5));
        // Dates that cannot be true mean "now".
        let mut odd = Clock::default();
        odd.new_song(&Report { at: Some(-1e9), ..said(5.5, 0.0, true) }, 100.0);
        assert!(near(odd.position(100.0), 5.5));
        odd.report(&Report { at: None, position: 90.5, ..said(0.0, 1.0, true) }, 101.0);
        assert!(near(odd.position(101.0), 90.5));
    }

    #[test]
    fn sleep_is_not_played_time() {
        let mut clock = started(10.5, 100.0);
        clock.wake(102.0);
        clock.wake(3600.0);
        assert!(near(clock.position(3600.0), 12.5));
        assert_eq!(clock.trust(), Trust::Guess);
    }

    #[test]
    fn a_long_song_stays_right_with_few_reports_and_a_player_that_drifts() {
        // The sound card runs a little faster than the clock of the PC.
        let truth = |now: f64| (now - 100.0) * 1.0002;
        let long = |now: f64| Report { duration: 9000.0, ..said(truth(now), now, true) };
        let mut clock = Clock::default();
        clock.new_song(&long(100.5), 100.5);
        let mut worst = 0.0f64;
        for second in 101..7300 {
            let now = f64::from(second);
            if second % 2 == 0 {
                clock.wake(now);
            }
            worst = worst.max((clock.position(now) - truth(now)).abs());
            if second % 54 == 0 {
                clock.report(&long(now + 0.013), now + 0.013);
            }
        }
        assert!(worst < 0.05, "{worst}");
    }
}
