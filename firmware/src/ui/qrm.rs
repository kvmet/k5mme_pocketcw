//! QRM: key each marching group before it reaches the floor.

use pocketcw_logic::{
    decoder::Decoded,
    downpour::State,
    input::Action,
    qrm::{COLUMNS, DEPTH, Event, MARCH, ROWS},
    settings::Settings,
};

use super::{Ui, draw_char, footer::INPUT_Y, settings::Section};
use crate::fonts::SMALL;
use crate::gfx::{CHAR_W, mix, rect, text_cols};
use crate::lcd::Lcd;
use crate::text::Text;
use crate::theme::{GOOD, MAIN};

const CELL_W: i32 = 56;
const TILE_W: i32 = 48;
const TILE_H: i32 = 20;
const STEP_W: i32 = (MAIN - COLUMNS as i32 * CELL_W) / MARCH as i32;
/// Height of one drop: half a group row.
const DROP_H: i32 = 12;
const TOP: i32 = 26;
const FLOOR: i32 = TOP + DEPTH as i32 * DROP_H;
const _: () = assert!(STEP_W > 0 && STEP_W <= CELL_W - TILE_W && FLOOR < INPUT_Y);

fn tile_at(column: usize, row: usize, x: u8, drop: u8) -> (i32, i32) {
    let left = x as i32 * STEP_W + column as i32 * CELL_W + (CELL_W - TILE_W) / 2;
    (left, TOP + (drop as i32 + 2 * row as i32) * DROP_H)
}

impl Ui {
    pub(super) fn draw_qrm(&mut self, lcd: &mut Lcd, s: &Settings) {
        self.header(lcd, s, "QRM", &[]);
        self.draw_game_keys(lcd, self.qrm.state());
        rect(lcd, 0, FLOOR, MAIN, 2, self.theme.accent);
        self.draw_qrm_groups(lcd);
        self.draw_qrm_score(lcd);
        let state = self.qrm.state();
        let chars = match state {
            State::Running | State::Paused => self.qrm.chars(),
            State::Ready | State::Over => self.qrm.set().chars(self.letters.level, s.last_practice),
        };
        self.draw_game_chars(lcd, self.qrm.set(), chars);
        match state {
            State::Ready => self.draw_banner(lcd, "F3 TO START"),
            State::Paused => self.draw_banner(lcd, "PAUSED"),
            State::Over => self.draw_banner(lcd, "GAME OVER"),
            State::Running => {}
        }
    }

    /// Draws the live groups over themselves and blanks the cleared ones.
    fn draw_qrm_groups(&self, lcd: &mut Lcd) {
        if self.qrm.state() == State::Ready {
            return;
        }
        let (x, drop) = self.qrm.position();
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let group = self.qrm.group(column, row);
                let at = tile_at(column, row, x, drop);
                if group.alive {
                    self.draw_group(lcd, at, group.text(), self.qrm.matched(group));
                }
            }
        }
    }

    /// A group's tile, with the characters you have keyed of it in green.
    fn draw_group(&self, lcd: &mut Lcd, (x, y): (i32, i32), text: &[u8], matched: usize) {
        let t = &self.theme;
        let tile = mix(t.accent, t.bg, 78);
        rect(lcd, x, y + 1, TILE_W, TILE_H, tile);
        rect(lcd, x, y + TILE_H - 1, TILE_W, 2, t.accent);
        let mut at = x + (TILE_W - text.len() as i32 * CHAR_W) / 2;
        for (i, &c) in text.iter().enumerate() {
            at += draw_char(lcd, &SMALL, at, y + 3, c, if i < matched { GOOD } else { t.fg }, tile);
        }
    }

    fn clear_group(&self, lcd: &mut Lcd, (x, y): (i32, i32)) {
        rect(lcd, x, y + 1, TILE_W, TILE_H, self.theme.bg);
    }

    fn draw_qrm_score(&self, lcd: &mut Lcd) {
        let game = &self.qrm;
        let line = Text::<27>::format(format_args!("SCORE {}  WAVE {}  BEST {}", game.score(), game.wave(), game.best()));
        text_cols(lcd, 2, INPUT_Y, line.as_str(), 27, self.theme.fg, self.theme.bg);
    }

    pub(super) fn qrm_act(&mut self, lcd: &mut Lcd, s: &mut Settings, action: Action) {
        match action {
            Action::Soft(0) => self.open_settings_at(lcd, s, Section::Keyer),
            Action::Soft(1) => {
                if self.qrm.next_set() {
                    self.draw(lcd, s);
                }
            }
            Action::Soft(2) => {
                match self.qrm.state() {
                    State::Running => self.qrm.pause(),
                    State::Paused => self.qrm.resume(self.now_ms),
                    State::Ready | State::Over => {
                        let seed = self.next_seed() ^ self.now_ms;
                        let chars = self.qrm.set().chars(self.letters.level, s.last_practice);
                        self.qrm.start(chars, seed, self.now_ms);
                    }
                }
                self.draw(lcd, s);
            }
            Action::Soft(3) => self.back(lcd, s),
            _ => {}
        }
    }

    pub(super) fn qrm_decoded(&mut self, lcd: &mut Lcd, s: &Settings, decoded: Decoded) {
        let Decoded::Char(c) = decoded else { return };
        if self.qrm.state() != State::Running {
            return;
        }
        let wave = self.qrm.wave();
        let hit = self.qrm.key(c, self.now_ms);
        if self.qrm.wave() != wave {
            self.draw(lcd, s);
            return;
        }
        if let Some((column, row)) = hit {
            let (x, drop) = self.qrm.position();
            self.clear_group(lcd, tile_at(column, row, x, drop));
            self.draw_qrm_score(lcd);
        }
        // The green characters follow what you have keyed.
        self.draw_qrm_groups(lcd);
    }

    pub(super) fn qrm_timeout(&mut self, lcd: &mut Lcd, s: &Settings, now_ms: u32) {
        let keying = !self.key_guard.quiet(now_ms);
        match self.qrm.step(now_ms, keying) {
            Event::Waited => {}
            Event::Over => self.draw(lcd, s),
            Event::Marched { x, drop } => {
                let (new_x, new_drop) = self.qrm.position();
                for row in 0..ROWS {
                    for column in 0..COLUMNS {
                        if !self.qrm.group(column, row).alive {
                            continue;
                        }
                        let (left, top) = tile_at(column, row, x, drop);
                        // Sideways, only the strip left behind needs clearing, which keeps the
                        // march from blinking.
                        if new_drop != drop {
                            self.clear_group(lcd, (left, top));
                        } else if new_x > x {
                            rect(lcd, left, top + 1, STEP_W, TILE_H, self.theme.bg);
                        } else {
                            rect(lcd, left + TILE_W - STEP_W, top + 1, STEP_W, TILE_H, self.theme.bg);
                        }
                    }
                }
                self.draw_qrm_groups(lcd);
            }
        }
    }
}
