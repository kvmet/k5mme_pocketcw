//! DOWNPOUR: characters fall into a well one at a time, and keying the falling one clears it.
//! A missed one stays where it lands. The game ends when a column is full.

use crate::drill::Kind;
use crate::letters::KOCH;
use crate::rng::Rng;
use crate::settings::Practice;
use crate::ticks;

pub const COLUMNS: usize = 9;
pub const ROWS: usize = 7;
/// Steps a character takes to fall one row.
pub const STEPS: u8 = 5;
/// Clears that raise the level by one.
const PER_LEVEL: u16 = 10;
pub const TOP_LEVEL: u8 = 10;
/// Time to fall one row at level 1, how much each level takes off, and the floor.
const ROW_MS: u32 = 1400;
const LEVEL_MS: u32 = 120;
const MIN_ROW_MS: u32 = 320;
/// The longest a landing waits for you to finish keying.
const HOLD_MS: u32 = 2500;

pub const MAGIC: [u8; 2] = *b"Rd";

/// What you pick to fall.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    /// What your last practice used.
    Last,
    Letters,
    Numbers,
    /// The characters of your Koch level.
    Koch,
}

impl Set {
    pub fn next(self) -> Set {
        match self {
            Set::Last => Set::Letters,
            Set::Letters => Set::Numbers,
            Set::Numbers => Set::Koch,
            Set::Koch => Set::Last,
        }
    }

    /// What falls, at `koch_level` and after practicing `last`. Before any practice, `Last` is
    /// your Koch level.
    pub fn chars(self, koch_level: u8, last: Option<Practice>) -> Chars {
        let koch = Chars::Koch(koch_level.clamp(1, KOCH.len() as u8));
        match (self, last) {
            (Set::Letters, _) => Chars::Letters,
            (Set::Numbers, _) => Chars::Numbers,
            (Set::Koch, _) | (Set::Last, None | Some(Practice::Drill(Kind::Koch))) => koch,
            (Set::Last, Some(Practice::Drill(Kind::Words | Kind::Ninja | Kind::Head))) => Chars::Letters,
            // Callsigns and contacts carry figures too.
            (Set::Last, Some(Practice::Drill(Kind::Calls) | Practice::Qso(_) | Practice::Hunt | Practice::Chew { .. })) => {
                Chars::Mixed
            }
        }
    }
}

/// The characters one game drops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chars {
    Letters,
    Numbers,
    /// Letters and figures.
    Mixed,
    /// The first characters of the Koch order, as many as the level.
    Koch(u8),
}

const ALPHANUMERIC: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

impl Chars {
    pub(crate) fn pool(self) -> &'static [u8] {
        match self {
            Chars::Letters => &ALPHANUMERIC[..26],
            Chars::Numbers => &ALPHANUMERIC[26..],
            Chars::Mixed => ALPHANUMERIC,
            Chars::Koch(level) => &KOCH[..level as usize],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    Running,
    Paused,
    Over,
}

/// The falling character, `step` steps below the top of the well.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Drop {
    pub c: u8,
    pub column: u8,
    pub step: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// Nothing is due, or the landing waits for your keying.
    Waited,
    Fell { from: Drop },
    /// The character joined its column, and the next one started.
    Landed { from: Drop },
    /// The character filled its column.
    Over { from: Drop },
}

pub struct Downpour {
    state: State,
    set: Set,
    /// What this game drops.
    chars: Chars,
    /// Each column's characters, bottom first.
    stack: [[u8; ROWS]; COLUMNS],
    height: [u8; COLUMNS],
    falling: Option<Drop>,
    /// The falling character is the same as the one before it.
    repeated: bool,
    rng: Rng,
    cleared: u16,
    score: u16,
    best: u16,
    next_at: u32,
    /// When the landing that now waits was due.
    held_since: Option<u32>,
}

impl Default for Downpour {
    fn default() -> Self {
        Self::new()
    }
}

impl Downpour {
    pub fn new() -> Downpour {
        Downpour {
            state: State::Ready,
            set: Set::Last,
            chars: Chars::Letters,
            stack: [[0; ROWS]; COLUMNS],
            height: [0; COLUMNS],
            falling: None,
            repeated: false,
            rng: Rng::new(1),
            cleared: 0,
            score: 0,
            best: 0,
            next_at: 0,
            held_since: None,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn set(&self) -> Set {
        self.set
    }

    /// What the game under way drops, or the last one dropped.
    pub fn chars(&self) -> Chars {
        self.chars
    }

    pub fn score(&self) -> u16 {
        self.score
    }

    /// The highest score since it was last cleared.
    pub fn best(&self) -> u16 {
        self.best
    }

    /// Sets the best score: the saved one at startup, or 0 to clear it.
    pub fn set_best(&mut self, best: u16) {
        self.best = best;
    }

    pub fn level(&self) -> u8 {
        (self.cleared / PER_LEVEL + 1).min(TOP_LEVEL as u16) as u8
    }

    pub fn falling(&self) -> Option<Drop> {
        self.falling
    }

    /// Column `column`'s characters, bottom first.
    pub fn column(&self, column: usize) -> &[u8] {
        &self.stack[column][..self.height[column] as usize]
    }

    /// Picks the next set and empties the well, unless a game is under way.
    pub fn next_set(&mut self) -> bool {
        if matches!(self.state, State::Running | State::Paused) {
            return false;
        }
        self.set = self.set.next();
        self.state = State::Ready;
        self.stack = [[0; ROWS]; COLUMNS];
        self.height = [0; COLUMNS];
        self.falling = None;
        true
    }

    pub fn start(&mut self, chars: Chars, seed: u32, now_ms: u32) {
        *self = Downpour {
            state: State::Running,
            set: self.set,
            chars,
            rng: Rng::new(seed),
            best: self.best,
            ..Downpour::new()
        };
        self.spawn(now_ms);
    }

    pub fn pause(&mut self) {
        if self.state == State::Running {
            self.state = State::Paused;
        }
    }

    pub fn resume(&mut self, now_ms: u32) {
        if self.state == State::Paused {
            self.state = State::Running;
            self.held_since = None;
            self.next_at = now_ms.wrapping_add(self.step_ms());
        }
    }

    /// When `step` next has something to do.
    pub fn deadline(&self) -> Option<u32> {
        (self.state == State::Running).then_some(self.next_at)
    }

    fn step_ms(&self) -> u32 {
        let row = ROW_MS.saturating_sub(LEVEL_MS * (self.level() - 1) as u32).max(MIN_ROW_MS);
        row / STEPS as u32
    }

    fn spawn(&mut self, now_ms: u32) {
        let column = self.rng.below(COLUMNS as u32) as u8;
        let pool = self.chars.pool();
        let last = self.falling.map(|d| d.c);
        let mut c = pool[self.rng.below(pool.len() as u32) as usize];
        // Repeats are fair, but a third in a row reads as a clear that didn't take.
        if self.repeated && Some(c) == last && pool.len() > 1 {
            let at = pool.iter().position(|&p| p == c).unwrap_or(0);
            c = pool[(at + 1 + self.rng.below(pool.len() as u32 - 1) as usize) % pool.len()];
        }
        self.repeated = Some(c) == last;
        self.falling = Some(Drop { c, column, step: 0 });
        self.held_since = None;
        self.next_at = now_ms.wrapping_add(self.step_ms());
    }

    /// Moves the game on at `now_ms`. While `keying`, a landing waits, so a character you are
    /// halfway through sending still counts.
    pub fn step(&mut self, now_ms: u32, keying: bool) -> Event {
        let Some(from) = self.falling else { return Event::Waited };
        if self.state != State::Running || !ticks::reached(now_ms, self.next_at) {
            return Event::Waited;
        }
        let column = from.column as usize;
        let floor = (ROWS - 1 - self.height[column] as usize) as u8 * STEPS;
        if from.step < floor {
            self.falling = Some(Drop { step: from.step + 1, ..from });
            self.next_at = now_ms.wrapping_add(self.step_ms());
            return Event::Fell { from };
        }
        let since = *self.held_since.get_or_insert(now_ms);
        if keying && !ticks::reached(now_ms, since.wrapping_add(HOLD_MS)) {
            self.next_at = now_ms.wrapping_add(self.step_ms());
            return Event::Waited;
        }
        self.stack[column][self.height[column] as usize] = from.c;
        self.height[column] += 1;
        if self.height[column] as usize == ROWS {
            self.state = State::Over;
            self.falling = None;
            return Event::Over { from };
        }
        self.spawn(now_ms);
        Event::Landed { from }
    }

    /// You keyed `c`. The falling character it cleared, if it matched.
    pub fn key(&mut self, c: u8, now_ms: u32) -> Option<Drop> {
        let drop = self.falling?;
        if self.state != State::Running || !c.eq_ignore_ascii_case(&drop.c) {
            return None;
        }
        self.score = self.score.saturating_add(self.level() as u16);
        self.best = self.best.max(self.score);
        self.cleared = self.cleared.saturating_add(1);
        self.spawn(now_ms);
        Some(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Downpour {
        let mut game = Downpour::new();
        game.start(Chars::Letters, 7, 0);
        game
    }

    /// Steps until the falling character lands, and returns that event and its time.
    fn land(game: &mut Downpour, mut now: u32) -> (Event, u32) {
        loop {
            now = game.deadline().unwrap().max(now);
            if let e @ (Event::Landed { .. } | Event::Over { .. }) = game.step(now, false) {
                return (e, now);
            }
        }
    }

    #[test]
    fn the_right_character_clears_and_scores() {
        let mut game = running();
        let drop = game.falling().unwrap();
        let wrong = if drop.c == b'A' { b'B' } else { b'A' };
        assert_eq!(game.key(wrong, 10), None);
        assert_eq!(game.key(drop.c.to_ascii_lowercase(), 10), Some(drop));
        assert_eq!(game.score(), 1);
    }

    #[test]
    fn a_missed_character_stacks() {
        let mut game = running();
        let drop = game.falling().unwrap();
        let (event, _) = land(&mut game, 0);
        assert!(matches!(event, Event::Landed { from } if from.step == (ROWS as u8 - 1) * STEPS));
        assert_eq!(game.column(drop.column as usize), [drop.c]);
    }

    #[test]
    fn a_full_column_ends_the_game() {
        let mut game = running();
        let mut now = 0;
        let column = loop {
            let (event, at) = land(&mut game, now);
            now = at;
            if let Event::Over { from } = event {
                break from.column as usize;
            }
        };
        assert_eq!(game.column(column).len(), ROWS);
        assert_eq!((game.state(), game.deadline()), (State::Over, None));
    }

    #[test]
    fn a_landing_waits_for_keying_but_not_forever() {
        let mut game = running();
        while game.falling().unwrap().step < (ROWS as u8 - 1) * STEPS {
            game.step(game.deadline().unwrap(), true);
        }
        let due = game.deadline().unwrap();
        let mut now = due;
        while game.step(now, true) == Event::Waited {
            now = game.deadline().unwrap();
        }
        assert!(now - due >= HOLD_MS && now - due < HOLD_MS + ROW_MS);
    }

    #[test]
    fn levels_speed_the_fall() {
        let mut game = running();
        let slow = game.step_ms();
        for _ in 0..PER_LEVEL {
            game.key(game.falling().unwrap().c, 0);
        }
        assert_eq!(game.level(), 2);
        assert!(game.step_ms() < slow);
    }

    #[test]
    fn a_koch_game_drops_only_your_level() {
        let mut game = Downpour::new();
        game.start(Set::Last.chars(3, Some(Practice::Drill(Kind::Koch))), 9, 0);
        for _ in 0..30 {
            let c = game.falling().unwrap().c;
            assert!(b"KMU".contains(&c));
            game.key(c, 0);
        }
    }

    #[test]
    fn two_characters_come_in_random_order() {
        let mut game = Downpour::new();
        game.start(Chars::Koch(2), 9, 0);
        let (mut before, mut last, mut repeats) = (0, 0, 0);
        for _ in 0..200 {
            let c = game.falling().unwrap().c;
            assert!(!(c == last && c == before), "three in a row");
            repeats += (c == last) as u32;
            (before, last) = (last, c);
            game.key(c, 0);
        }
        assert!(repeats > 20, "{repeats} repeats");
    }

    #[test]
    fn last_follows_your_practice() {
        let last = |practice| Set::Last.chars(5, practice);
        assert_eq!(last(None), Chars::Koch(5));
        assert_eq!(last(Some(Practice::Drill(Kind::Words))), Chars::Letters);
        assert_eq!(last(Some(Practice::Hunt)), Chars::Mixed);
        assert_eq!(Set::Numbers.chars(5, Some(Practice::Hunt)), Chars::Numbers);
    }

    #[test]
    fn the_best_score_outlasts_a_game_until_cleared() {
        let mut game = running();
        game.set_best(50);
        game.key(game.falling().unwrap().c, 0);
        game.start(Chars::Letters, 1, 0);
        assert_eq!(game.best(), 50);
        game.set_best(0);
        assert_eq!(game.best(), 0);
    }

    #[test]
    fn a_paused_game_holds_still() {
        let mut game = running();
        game.pause();
        assert_eq!(game.deadline(), None);
        assert_eq!(game.key(game.falling().unwrap().c, 0), None);
        assert!(!game.next_set());
        game.resume(5000);
        assert!(game.deadline().unwrap() > 5000);
    }
}
