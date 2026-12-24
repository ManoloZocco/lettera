//! The Pomodoro timer: sessions of writing with breaks between them. The time of now is a parameter.

/// What the timer counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Work,
    ShortBreak,
    LongBreak,
}

/// How long each phase is, in minutes, and how many sessions there are before a long break.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lengths {
    pub work: f64,
    pub short_break: f64,
    pub long_break: f64,
    pub sessions: f64,
}

impl Lengths {
    fn ms(&self, phase: Phase) -> i64 {
        let minutes = match phase {
            Phase::Work => self.work,
            Phase::ShortBreak => self.short_break,
            Phase::LongBreak => self.long_break,
        };
        // From a file it can be anything: with nothing to count the phases would never stop changing.
        (minutes.clamp(1.0, 1440.0) * 60_000.0) as i64
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clock {
    /// It ends at this instant.
    Until(i64),
    /// It is paused, with this left.
    Paused(i64),
}

/// A timer that was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pomodoro {
    phase: Phase,
    clock: Clock,
    /// The sessions finished since the last long break.
    finished: u32,
}

impl Pomodoro {
    pub fn start(lengths: &Lengths, now: i64) -> Self {
        let clock = Clock::Until(now + lengths.ms(Phase::Work));
        Pomodoro { phase: Phase::Work, clock, finished: 0 }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_paused(&self) -> bool {
        matches!(self.clock, Clock::Paused(_))
    }

    /// Which session of the cycle this is; in a break, how many are finished.
    pub fn session(&self) -> u32 {
        self.finished + u32::from(self.phase == Phase::Work)
    }

    /// Pauses, or goes on from where it was paused.
    pub fn pause(&mut self, now: i64) {
        self.clock = match self.clock {
            Clock::Until(end) => Clock::Paused((end - now).max(0)),
            Clock::Paused(left) => Clock::Until(now + left),
        };
    }

    pub fn ms_left(&self, now: i64) -> i64 {
        match self.clock {
            Clock::Until(end) => (end - now).max(0),
            Clock::Paused(left) => left,
        }
    }

    /// Goes to the next phase if this one is over, and says which one has finished. The next one
    /// starts now, also if the computer slept in the meantime.
    pub fn tick(&mut self, lengths: &Lengths, now: i64) -> Option<Phase> {
        if self.is_paused() || self.ms_left(now) > 0 {
            return None;
        }
        let over = self.phase;
        self.phase = if over != Phase::Work {
            Phase::Work
        } else if f64::from(self.finished + 1) >= lengths.sessions {
            self.finished = 0;
            Phase::LongBreak
        } else {
            self.finished += 1;
            Phase::ShortBreak
        };
        self.clock = Clock::Until(now + lengths.ms(self.phase));
        Some(over)
    }
}

/// Minutes and seconds, as a clock shows what is left: a second that has begun counts.
pub fn clock(ms: i64) -> String {
    let seconds = (ms.max(0) + 999) / 1000;
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENGTHS: Lengths = Lengths { work: 25.0, short_break: 5.0, long_break: 15.0, sessions: 2.0 };
    const MINUTE: i64 = 60_000;

    #[test]
    fn a_long_break_comes_after_the_sessions_of_a_cycle() {
        let mut now = 1_000;
        let mut timer = Pomodoro::start(&LENGTHS, now);
        let mut phases = Vec::new();
        for _ in 0..5 {
            let left = timer.ms_left(now);
            phases.push((timer.phase(), timer.session(), left / MINUTE));
            assert_eq!(timer.tick(&LENGTHS, now + left - 1), None);
            now += left;
            assert_eq!(timer.tick(&LENGTHS, now), phases.last().map(|(phase, ..)| *phase));
        }
        let expected = [
            (Phase::Work, 1, 25),
            (Phase::ShortBreak, 1, 5),
            (Phase::Work, 2, 25),
            (Phase::LongBreak, 0, 15),
            (Phase::Work, 1, 25),
        ];
        assert_eq!(phases, expected);
    }

    #[test]
    fn a_length_from_a_file_can_be_anything() {
        for (work, minutes) in [(0.0, 1), (-3.0, 1), (0.5, 1), (1e300, 1440)] {
            let timer = Pomodoro::start(&Lengths { work, ..LENGTHS }, 0);
            assert_eq!(timer.ms_left(0), minutes * MINUTE, "{work}");
        }
    }

    #[test]
    fn a_pause_stops_the_time() {
        let mut timer = Pomodoro::start(&LENGTHS, 0);
        timer.pause(10 * MINUTE);
        assert!(timer.is_paused());
        assert_eq!((timer.tick(&LENGTHS, 90 * MINUTE), timer.ms_left(90 * MINUTE)), (None, 15 * MINUTE));
        timer.pause(90 * MINUTE);
        assert_eq!(timer.ms_left(91 * MINUTE), 14 * MINUTE);
    }

    #[test]
    fn a_computer_that_slept_goes_on_by_one_phase() {
        let mut timer = Pomodoro::start(&LENGTHS, 0);
        assert_eq!(timer.tick(&LENGTHS, 600 * MINUTE), Some(Phase::Work));
        assert_eq!((timer.phase(), timer.ms_left(600 * MINUTE)), (Phase::ShortBreak, 5 * MINUTE));
        assert_eq!(timer.tick(&LENGTHS, 600 * MINUTE), None);
    }

    #[test]
    fn a_second_that_has_begun_counts() {
        assert_eq!([clock(25 * MINUTE), clock(59_001), clock(1), clock(0), clock(120 * MINUTE)], ["25:00", "01:00", "00:01", "00:00", "120:00"]);
    }
}
