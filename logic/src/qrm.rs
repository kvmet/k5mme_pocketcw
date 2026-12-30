//! QRM: groups of characters march across the screen and down, and keying a whole group clears
//! it. The game ends when a group reaches the floor.

use crate::downpour::{Chars, Set, State};
use crate::rng::Rng;
use crate::ticks;

pub const MAGIC: [u8; 2] = *b"Rq";
pub const COLUMNS: usize = 4;
pub const ROWS: usize = 3;
const GROUPS: usize = COLUMNS * ROWS;
pub const MAX_LEN: usize = 4;
/// Sideways steps from one wall to the other.
pub const MARCH: u8 = 12;
/// Heights from the top to the floor, in half group rows: a group is 2 tall.
pub const DEPTH: u8 = 14;
/// Time per step in wave 1, how much each wave takes off, and the floor.
const STEP_MS: u32 = 900;
const WAVE_MS: u32 = 80;
const MIN_STEP_MS: u32 = 260;
/// Waves between one length of group and the next.
const WAVES_PER_LEN: u16 = 3;
/// The longest the last drop waits for you to finish keying.
const HOLD_MS: u32 = 2500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// Nothing is due, or the last drop waits for your keying.
    Waited,
    /// The groups moved from `x` steps right and `drop` heights down.
    Marched { x: u8, drop: u8 },
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Group {
    chars: [u8; MAX_LEN],
    len: u8,
    pub alive: bool,
}

impl Group {
    pub fn text(&self) -> &[u8] {
        &self.chars[..self.len as usize]
    }
}

pub struct Qrm {
    state: State,
    set: Set,
    chars: Chars,
    groups: [Group; GROUPS],
    x: u8,
    drop: u8,
    leftward: bool,
    /// The last characters you keyed, newest last.
    keyed: [u8; MAX_LEN],
    keyed_len: u8,
    rng: Rng,
    wave: u16,
    score: u16,
    best: u16,
    next_at: u32,
    held_since: Option<u32>,
}

impl Default for Qrm {
    fn default() -> Self {
        Self::new()
    }
}

impl Qrm {
    pub fn new() -> Qrm {
        Qrm {
            state: State::Ready,
            set: Set::Last,
            chars: Chars::Letters,
            groups: [Group { chars: [0; MAX_LEN], len: 0, alive: false }; GROUPS],
            x: 0,
            drop: 0,
            leftward: false,
            keyed: [0; MAX_LEN],
            keyed_len: 0,
            rng: Rng::new(1),
            wave: 1,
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

    pub fn chars(&self) -> Chars {
        self.chars
    }

    pub fn score(&self) -> u16 {
        self.score
    }

    pub fn best(&self) -> u16 {
        self.best
    }

    pub fn set_best(&mut self, best: u16) {
        self.best = best;
    }

    pub fn wave(&self) -> u16 {
        self.wave
    }

    /// Steps right of the left wall, and heights down from the top.
    pub fn position(&self) -> (u8, u8) {
        (self.x, self.drop)
    }

    /// The group in `column` and `row`, row 0 at the top.
    pub fn group(&self, column: usize, row: usize) -> &Group {
        &self.groups[row * COLUMNS + column]
    }

    /// How many of the group's first characters you have just keyed.
    pub fn matched(&self, group: &Group) -> usize {
        let keyed = &self.keyed[..self.keyed_len as usize];
        (1..=keyed.len().min(group.len as usize)).rev().find(|&n| keyed.ends_with(&group.text()[..n])).unwrap_or(0)
    }

    /// Picks the next set, unless a game is under way.
    pub fn next_set(&mut self) -> bool {
        if matches!(self.state, State::Running | State::Paused) {
            return false;
        }
        *self = Qrm { set: self.set.next(), best: self.best, ..Qrm::new() };
        true
    }

    pub fn start(&mut self, chars: Chars, seed: u32, now_ms: u32) {
        *self = Qrm { state: State::Running, set: self.set, chars, rng: Rng::new(seed), best: self.best, ..Qrm::new() };
        self.muster(now_ms);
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

    pub fn deadline(&self) -> Option<u32> {
        (self.state == State::Running).then_some(self.next_at)
    }

    fn step_ms(&self) -> u32 {
        STEP_MS.saturating_sub(WAVE_MS.saturating_mul(self.wave as u32 - 1)).max(MIN_STEP_MS)
    }

    fn group_len(&self) -> u8 {
        (2 + (self.wave - 1) / WAVES_PER_LEN).min(MAX_LEN as u16) as u8
    }

    /// A fresh wave at the top.
    fn muster(&mut self, now_ms: u32) {
        let pool = self.chars.pool();
        let len = self.group_len();
        for i in 0..GROUPS {
            let mut chars = [0; MAX_LEN];
            // A few tries for a group not already there; a small set may not have enough.
            for _ in 0..8 {
                for c in &mut chars[..len as usize] {
                    *c = pool[self.rng.below(pool.len() as u32) as usize];
                }
                if !self.groups[..i].iter().any(|g| g.chars == chars) {
                    break;
                }
            }
            self.groups[i] = Group { chars, len, alive: true };
        }
        (self.x, self.drop, self.leftward) = (0, 0, false);
        self.keyed_len = 0;
        self.held_since = None;
        self.next_at = now_ms.wrapping_add(self.step_ms());
    }

    /// The height the lowest live group reaches.
    fn bottom(&self) -> u8 {
        let row = self.groups.iter().rposition(|g| g.alive).map_or(0, |i| i / COLUMNS);
        self.drop + 2 * (row as u8 + 1)
    }

    /// Moves the game on at `now_ms`. While `keying`, the drop that would end it waits.
    pub fn step(&mut self, now_ms: u32, keying: bool) -> Event {
        if self.state != State::Running || !ticks::reached(now_ms, self.next_at) {
            return Event::Waited;
        }
        let at_wall = if self.leftward { self.x == 0 } else { self.x == MARCH };
        if at_wall && self.bottom() + 1 >= DEPTH {
            let since = *self.held_since.get_or_insert(now_ms);
            if keying && !ticks::reached(now_ms, since.wrapping_add(HOLD_MS)) {
                self.next_at = now_ms.wrapping_add(self.step_ms());
                return Event::Waited;
            }
        }
        let from = Event::Marched { x: self.x, drop: self.drop };
        self.next_at = now_ms.wrapping_add(self.step_ms());
        if at_wall {
            self.drop += 1;
            self.leftward = !self.leftward;
            if self.bottom() >= DEPTH {
                self.state = State::Over;
                return Event::Over;
            }
        } else if self.leftward {
            self.x -= 1;
        } else {
            self.x += 1;
        }
        from
    }

    /// You keyed `c`. The group it completed, as (column, row); the lowest when several match.
    /// Clearing the last one starts the next wave.
    pub fn key(&mut self, c: u8, now_ms: u32) -> Option<(usize, usize)> {
        if self.state != State::Running {
            return None;
        }
        if self.keyed_len as usize == MAX_LEN {
            self.keyed.copy_within(1.., 0);
            self.keyed_len -= 1;
        }
        self.keyed[self.keyed_len as usize] = c.to_ascii_uppercase();
        self.keyed_len += 1;
        let i = (0..GROUPS).rev().find(|&i| {
            let g = &self.groups[i];
            g.alive && self.matched(g) == g.len as usize
        })?;
        self.groups[i].alive = false;
        self.keyed_len = 0;
        self.score = self.score.saturating_add((self.groups[i].len as u16).saturating_mul(self.wave));
        self.best = self.best.max(self.score);
        if !self.groups.iter().any(|g| g.alive) {
            self.wave = self.wave.saturating_add(1);
            self.muster(now_ms);
        }
        Some((i % COLUMNS, i / COLUMNS))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Qrm {
        let mut game = Qrm::new();
        game.start(Chars::Letters, 7, 0);
        game
    }

    fn key_group(game: &mut Qrm, column: usize, row: usize) -> Option<(usize, usize)> {
        let group = *game.group(column, row);
        group.text().iter().filter_map(|&c| game.key(c, 0)).last()
    }

    #[test]
    fn keying_a_whole_group_clears_it() {
        let mut game = running();
        let group = *game.group(1, 2);
        assert_eq!(game.key(group.text()[0], 0), None);
        assert_eq!(game.matched(&group), 1);
        assert_eq!(game.key(group.text()[1], 0), Some((1, 2)));
        assert!(!game.group(1, 2).alive);
        assert_eq!(game.score(), 2);
    }

    #[test]
    fn a_mistake_needs_no_clearing() {
        let mut game = running();
        game.key(b'?', 0);
        assert_eq!(key_group(&mut game, 0, 0), Some((0, 0)));
    }

    #[test]
    fn a_cleared_wave_brings_a_faster_one() {
        let mut game = running();
        let slow = game.step_ms();
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                if game.group(column, row).alive && game.wave() == 1 {
                    key_group(&mut game, column, row);
                }
            }
        }
        assert_eq!(game.wave(), 2);
        assert!(game.group(0, 0).alive && game.step_ms() < slow);
    }

    #[test]
    fn groups_march_down_to_the_floor() {
        let mut game = running();
        let mut now = 0;
        loop {
            now = game.deadline().unwrap().max(now);
            if game.step(now, false) == Event::Over {
                break;
            }
            assert!(game.position().0 <= MARCH);
        }
        assert_eq!(game.position().1 + 2 * ROWS as u8, DEPTH);
        assert_eq!(game.deadline(), None);
    }

    #[test]
    fn the_last_drop_waits_for_keying_but_not_forever() {
        let mut game = running();
        let mut now = 0;
        let mut waited = false;
        loop {
            now = game.deadline().unwrap().max(now);
            match game.step(now, true) {
                Event::Waited => waited = true,
                Event::Over => break,
                Event::Marched { .. } => {}
            }
        }
        assert!(waited);
    }
}
