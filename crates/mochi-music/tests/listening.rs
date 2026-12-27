//! Whole listening sessions with players of different habits. What counts is what a
//! person notices: how far the lines are from the moment when they are sung.

use mochi_music::{Clock, Lyrics, Report};

/// A player with a true position, that is only told now and then.
struct Player {
    /// What was heard: `(from, position, speed)`, one after another.
    parts: Vec<(f64, f64, f64)>,
    /// Cuts positions to whole seconds.
    whole: bool,
    /// The last thing it told: position, when, and its number.
    told: (f64, f64, i64),
    playing: bool,
}

impl Player {
    fn new(now: f64) -> Self {
        let mut player =
            Self { parts: vec![(now, 0.0, 1.0)], whole: false, told: (0.0, now, 0), playing: true };
        player.tell(now);
        player
    }

    fn truth(&self, now: f64) -> f64 {
        let (from, position, speed) = *self.parts.iter().rev().find(|part| part.0 <= now).expect("has begun");
        position + (now - from) * speed
    }

    fn change(&mut self, now: f64, position: f64, speed: f64) {
        self.parts.push((now, position, speed));
    }

    /// Gives a new position.
    fn tell(&mut self, now: f64) {
        let truth = self.truth(now);
        self.told = (if self.whole { truth.floor() } else { truth }, now, self.told.2 + 1);
    }

    fn report(&self) -> Report {
        let (position, at, mark) = self.told;
        Report { position, at: Some(at), mark, playing: self.playing, rate: 1.0, duration: 240.0 }
    }
}

/// A line every 2.7 seconds.
fn song() -> Lyrics {
    let row = |i: i32| {
        let time = f64::from(i) * 2.7;
        format!("[{:02}:{:05.2}]line {i}\n", (time / 60.0) as i32, time % 60.0)
    };
    Lyrics::parse(&(1..80).map(row).collect::<String>(), 240.0)
}

/// MOCHI looks at the player every two seconds while music plays.
fn looks(clock: &mut Clock, player: &Player, from: f64, to: f64) {
    let mut now = from;
    while now < to {
        clock.report(&player.report(), now);
        now += 2.0;
    }
}

/// The longest time, in seconds, during which another line was shown than was sung.
fn worst(lyrics: &Lyrics, clock: &Clock, player: &Player, from: f64, to: f64) -> f64 {
    let (mut now, mut wrong, mut most) = (from, 0.0f64, 0.0f64);
    while now < to {
        let same = lyrics.line_at(clock.position(now)) == lyrics.line_at(player.truth(now));
        wrong = if same { 0.0 } else { wrong + 0.001 };
        most = most.max(wrong);
        now += 0.001;
    }
    most
}

#[test]
fn a_player_that_only_tells_changes_is_followed_through_a_whole_song() {
    let lyrics = song();
    let mut player = Player::new(100.0);
    let mut clock = Clock::default();
    clock.new_song(&player.report(), 100.004);
    // A minute without a word from the player; MOCHI looks every two seconds.
    for step in 0..30 {
        let now = 100.0 + f64::from(step) * 2.0;
        clock.report(&player.report(), now);
        assert!(worst(&lyrics, &clock, &player, now, now + 2.0) < 0.02, "{now}");
    }

    // Pause for 20 seconds: the player says "paused" and tells no position.
    let stopped = player.truth(160.0);
    player.change(160.0, stopped, 0.0);
    player.playing = false;
    clock.report(&player.report(), 160.03);
    let held = clock.position(160.03);
    assert_eq!(clock.position(180.0), held, "nothing moves in a pause");
    assert!(worst(&lyrics, &clock, &player, 160.03, 180.0) < 0.05);

    // It goes on, and the position comes a moment later.
    player.change(180.0, stopped, 1.0);
    player.playing = true;
    clock.report(&player.report(), 180.02);
    assert!(worst(&lyrics, &clock, &player, 180.02, 180.4) < 0.06);
    player.tell(180.4);
    clock.report(&player.report(), 180.41);
    assert!(worst(&lyrics, &clock, &player, 180.41, 200.0) < 0.06);

    // Forward, back, and to the start again.
    for (now, to) in [(200.0, 150.0), (210.0, 31.0), (220.0, 0.0)] {
        looks(&mut clock, &player, now - 18.0, now);
        player.change(now, to, 1.0);
        player.tell(now);
        clock.report(&player.report(), now + 0.02);
        assert_eq!(lyrics.line_at(clock.position(now + 0.021)), lyrics.line_at(player.truth(now + 0.021)));
        assert!(worst(&lyrics, &clock, &player, now + 0.02, now + 9.0) < 0.02, "{to}");
    }
}

#[test]
fn a_player_that_tells_often_but_not_exactly_does_not_make_lines_twitch() {
    let lyrics = song();
    let mut player = Player::new(100.0);
    let mut clock = Clock::default();
    clock.new_song(&player.report(), 100.0);
    let (mut now, mut before, mut changes) = (100.0, None, 0);
    for step in 0..230 {
        // Every second or so, and up to 80 ms off in either direction.
        now += 0.9;
        player.tell(now);
        player.told.0 += 0.08 * f64::from(step * 7 % 11 - 5) / 5.0;
        clock.report(&player.report(), now + 0.01);
        assert!(worst(&lyrics, &clock, &player, now + 0.01, now + 0.91) < 0.1, "{now}");
        for part in 0..90 {
            let line = lyrics.line_at(clock.position(now + 0.01 + f64::from(part) * 0.01));
            assert!(line >= before, "a line went back at {now}");
            changes += i32::from(line != before);
            before = line;
        }
    }
    assert!((74..=77).contains(&changes), "every line came once: {changes}");
}

#[test]
fn whole_seconds_are_as_good_as_they_can_be() {
    let lyrics = song();
    let mut player = Player { whole: true, ..Player::new(100.0) };
    let mut clock = Clock::default();
    player.tell(107.4);
    clock.new_song(&player.report(), 107.4);
    assert!(worst(&lyrics, &clock, &player, 107.4, 109.0) <= 0.51);
    let mut now = 107.4;
    while now < 160.0 {
        now += 1.13;
        player.tell(now);
        clock.report(&player.report(), now);
    }
    // Many reports together say more than each of them.
    assert!(worst(&lyrics, &clock, &player, now, now + 40.0) < 0.15);
}

#[test]
fn pictures_per_second_do_not_change_when_a_line_comes() {
    let lyrics = song();
    let clock = {
        let mut clock = Clock::default();
        clock.new_song(&Player::new(100.0).report(), 100.0);
        clock
    };
    // The moments at which each line is first seen, drawn at different speeds.
    let seen = |step: f64| {
        let (mut now, mut last, mut times) = (100.0, None, Vec::new());
        while now < 180.0 {
            let line = lyrics.line_at(clock.position(now));
            if line != last {
                (last, _) = (line, times.push(now));
            }
            now += step;
        }
        times
    };
    let (quick, slow) = (seen(1.0 / 240.0), seen(1.0 / 15.0));
    assert_eq!(quick.len(), slow.len());
    // Later by one picture at most, and never sooner.
    assert!(quick.iter().zip(&slow).all(|(a, b)| (-0.005..=0.0667 + 0.005).contains(&(b - a))));
}

#[test]
fn a_correction_moves_all_lines_by_the_same_time() {
    let lyrics = song();
    for later in [-0.5, -0.1, 0.0, 0.25, 0.5] {
        for index in [0usize, 5, 40] {
            let start = lyrics.lines[index].start + later;
            let shown = |position: f64| lyrics.line_at(position - later);
            assert_eq!(shown(start + 0.001), Some(index), "{later}");
            assert_eq!(shown(start - 0.001), index.checked_sub(1), "{later}");
        }
    }
}
