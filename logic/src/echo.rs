//! ECHO: the device sends a sequence of characters and you key it back. Each round that you get
//! right adds one character, and the first mistake ends the game.

use core::fmt::Write;

use crate::downpour::{Chars, Set};
use crate::morse;
use crate::player::MAX_TEXT;
use crate::rng::Rng;
use crate::text::Text;

pub const MAGIC: [u8; 2] = *b"Re";
/// The longest sequence: what one transmission holds.
pub const MAX_LEN: usize = MAX_TEXT;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    /// The device is sending the sequence.
    Playing,
    /// Your turn to key it back.
    Answering,
    Paused,
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    Right,
    /// The whole sequence was right, and a longer one comes next.
    Round,
    Wrong,
    /// The whole of the longest sequence was right.
    Done,
}

pub struct Echo {
    state: State,
    set: Set,
    chars: Chars,
    sequence: [u8; MAX_LEN],
    len: u8,
    /// Characters of the sequence keyed back this round.
    got: u8,
    /// What you keyed in place of the next one.
    wrong: Option<u8>,
    rng: Rng,
    /// The longest sequence keyed back.
    score: u16,
    best: u16,
}

impl Default for Echo {
    fn default() -> Self {
        Self::new()
    }
}

impl Echo {
    pub fn new() -> Echo {
        Echo {
            state: State::Ready,
            set: Set::Last,
            chars: Chars::Letters,
            sequence: [0; MAX_LEN],
            len: 0,
            got: 0,
            wrong: None,
            rng: Rng::new(1),
            score: 0,
            best: 0,
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    /// A game is under way and not paused.
    pub fn running(&self) -> bool {
        matches!(self.state, State::Playing | State::Answering)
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

    pub fn sequence(&self) -> &[u8] {
        &self.sequence[..self.len as usize]
    }

    pub fn got(&self) -> usize {
        self.got as usize
    }

    pub fn wrong(&self) -> Option<u8> {
        self.wrong
    }

    /// The sequence as the player sends it.
    pub fn text(&self) -> Text<MAX_TEXT> {
        let mut text = Text::new();
        for c in self.sequence() {
            let _ = text.write_str(morse::text(c));
        }
        text
    }

    /// Picks the next set, unless a game is under way.
    pub fn next_set(&mut self) -> bool {
        if self.running() || self.state == State::Paused {
            return false;
        }
        *self = Echo { set: self.set.next(), best: self.best, ..Echo::new() };
        true
    }

    pub fn start(&mut self, chars: Chars, seed: u32) {
        *self = Echo { state: State::Playing, set: self.set, chars, rng: Rng::new(seed), best: self.best, ..Echo::new() };
        self.extend();
    }

    /// Adds a character; false when the text has no room for it.
    fn extend(&mut self) -> bool {
        let pool = self.chars.pool();
        let c = pool[self.rng.below(pool.len() as u32) as usize];
        if self.text().len() + morse::text(&c).len() > MAX_TEXT {
            return false;
        }
        self.sequence[self.len as usize] = c;
        self.len += 1;
        true
    }

    /// The sequence finished sending.
    pub fn played(&mut self) {
        if self.state == State::Playing {
            self.state = State::Answering;
            self.got = 0;
        }
    }

    pub fn pause(&mut self) {
        if self.running() {
            self.state = State::Paused;
        }
    }

    /// Goes on by sending the sequence again.
    pub fn resume(&mut self) {
        if self.state == State::Paused {
            self.state = State::Playing;
            self.got = 0;
        }
    }

    /// You keyed `c`; None when it is not your turn.
    pub fn key(&mut self, c: u8) -> Option<Answer> {
        if self.state != State::Answering {
            return None;
        }
        if !c.eq_ignore_ascii_case(&self.sequence[self.got as usize]) {
            self.wrong = Some(c);
            self.state = State::Over;
            return Some(Answer::Wrong);
        }
        self.got += 1;
        if self.got < self.len {
            return Some(Answer::Right);
        }
        self.score = self.len as u16;
        self.best = self.best.max(self.score);
        if (self.len as usize) < MAX_LEN && self.extend() {
            self.state = State::Playing;
            self.got = 0;
            Some(Answer::Round)
        } else {
            self.state = State::Over;
            Some(Answer::Done)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> Echo {
        let mut game = Echo::new();
        game.start(Chars::Letters, 7);
        game
    }

    fn answer(game: &mut Echo) -> Option<Answer> {
        game.played();
        let sequence = game.sequence;
        let len = game.len as usize;
        sequence[..len].iter().map(|&c| game.key(c.to_ascii_lowercase())).last().flatten()
    }

    #[test]
    fn each_round_adds_a_character_to_the_same_sequence() {
        let mut game = running();
        let first = game.sequence()[0];
        assert_eq!(answer(&mut game), Some(Answer::Round));
        assert_eq!((game.sequence().len(), game.sequence()[0]), (2, first));
        assert_eq!(answer(&mut game), Some(Answer::Round));
        assert_eq!((game.score(), game.best()), (2, 2));
    }

    #[test]
    fn a_mistake_ends_the_game() {
        let mut game = running();
        game.played();
        assert_eq!(game.key(b'?'), Some(Answer::Wrong));
        assert_eq!((game.state(), game.wrong(), game.score()), (State::Over, Some(b'?'), 0));
    }

    #[test]
    fn keys_count_only_on_your_turn() {
        let mut game = running();
        assert_eq!(game.key(game.sequence()[0]), None);
        game.played();
        game.pause();
        assert_eq!(game.key(game.sequence()[0]), None);
        game.resume();
        assert_eq!(game.state(), State::Playing);
    }

    #[test]
    fn the_longest_sequence_ends_the_game() {
        let mut game = running();
        while answer(&mut game) == Some(Answer::Round) {}
        assert_eq!((game.state(), game.score() as usize), (State::Over, MAX_LEN));
        assert_eq!(game.text().len(), MAX_TEXT);
    }
}
