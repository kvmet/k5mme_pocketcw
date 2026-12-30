//! The games' best scores: loading them at startup, and saving the ones that changed.

use pocketcw_logic::{best, downpour, downpour::State, echo, qrm};

use super::Ui;

/// The games with a saved best score, in the order of `load_best`.
pub const GAMES: usize = 3;

impl Ui {
    /// The best scores saved before.
    pub fn load_best(&mut self, saved: [u16; GAMES]) {
        self.downpour.set_best(saved[0]);
        self.qrm.set_best(saved[1]);
        self.echo.set_best(saved[2]);
        self.best_saved = saved;
    }

    /// Game `game`'s best score record when it has changed and should be saved now: once the
    /// game stops, or at any time with `now`.
    pub fn take_best(&mut self, game: usize, now: bool) -> Option<[u8; best::RECORD_LEN]> {
        let (score, running, magic) = match game {
            0 => (self.downpour.best(), self.downpour.state() == State::Running, downpour::MAGIC),
            1 => (self.qrm.best(), self.qrm.state() == State::Running, qrm::MAGIC),
            _ => (self.echo.best(), self.echo.running(), echo::MAGIC),
        };
        let due = score != self.best_saved[game] && (now || !running);
        if due {
            self.best_saved[game] = score;
        }
        due.then(|| best::encode(magic, score))
    }
}
