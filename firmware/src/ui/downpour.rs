//! DOWNPOUR: key each falling character before it lands.

use pocketcw_logic::{
    decoder::Decoded,
    downpour::{COLUMNS, Chars, Drop, Event, ROWS, STEPS, Set, State},
    input::Action,
    settings::Settings,
};

use super::{Ui, char_cells, draw_char, footer::INPUT_Y, settings::Section};
use crate::fonts::SMALL;
use crate::gfx::{CHAR_W, mix, rect, text, text_cols};
use crate::lcd::Lcd;
use crate::text::Text;
use crate::theme::{BAD, GOOD, MAIN};

const CELL_W: i32 = MAIN / COLUMNS as i32;
const CELL_H: i32 = 25;
const WELL_X: i32 = (MAIN - CELL_W * COLUMNS as i32) / 2;
const WELL_Y: i32 = 26;
const WELL_H: i32 = CELL_H * ROWS as i32;
const STEP_H: i32 = CELL_H / STEPS as i32;
const _: () = assert!(CELL_H % STEPS as i32 == 0 && WELL_Y + WELL_H < INPUT_Y);

/// The top left of the cell `row` rows up from the floor.
fn cell(column: usize, row: usize) -> (i32, i32) {
    (WELL_X + column as i32 * CELL_W, WELL_Y + (ROWS - 1 - row) as i32 * CELL_H)
}

fn falling_at(drop: Drop) -> (i32, i32) {
    (WELL_X + drop.column as i32 * CELL_W, WELL_Y + drop.step as i32 * STEP_H)
}

impl Ui {
    pub(super) fn draw_downpour(&mut self, lcd: &mut Lcd, s: &Settings) {
        self.header(lcd, s, "DOWNPOUR", &[]);
        self.draw_game_keys(lcd, self.downpour.state());
        rect(lcd, 0, WELL_Y + WELL_H, MAIN, 1, self.theme.rule());
        for column in 0..COLUMNS {
            for (row, &c) in self.downpour.column(column).iter().enumerate() {
                self.draw_tile(lcd, cell(column, row), c, false);
            }
        }
        if let Some(drop) = self.downpour.falling() {
            self.draw_tile(lcd, falling_at(drop), drop.c, true);
        }
        self.draw_downpour_score(lcd);
        let game = &self.downpour;
        let chars = match game.state() {
            State::Running | State::Paused => game.chars(),
            State::Ready | State::Over => game.set().chars(self.letters.level, s.last_practice),
        };
        self.draw_game_chars(lcd, game.set(), chars);
        match self.downpour.state() {
            State::Ready => self.draw_banner(lcd, "F3 TO START"),
            State::Paused => self.draw_banner(lcd, "PAUSED"),
            State::Over => self.draw_banner(lcd, "GAME OVER"),
            State::Running => {}
        }
    }

    pub(super) fn draw_game_chars(&mut self, lcd: &mut Lcd, set: Set, chars: Chars) {
        let from = if set == Set::Last { "LAST PRACTICE" } else { "CHARACTERS" };
        let name = match chars {
            Chars::Letters => Text::<12>::format(format_args!("A-Z")),
            Chars::Numbers => Text::format(format_args!("0-9")),
            Chars::Mixed => Text::format(format_args!("A-Z 0-9")),
            Chars::Koch(level) => Text::format(format_args!("KOCH {level}")),
        };
        let line = Text::<38>::format(format_args!("{from}: {}", name.as_str()));
        self.set_footer(lcd, line.as_str());
    }

    pub(super) fn draw_game_keys(&self, lcd: &mut Lcd, state: State) {
        let (set, go) = match state {
            State::Running => ("", "STOP"),
            State::Paused => ("", "GO"),
            State::Ready | State::Over => ("CHRS", "GO"),
        };
        self.softkeys(lcd, ["SET", set, go, "BACK"]);
    }

    fn draw_tile(&self, lcd: &mut Lcd, (x, y): (i32, i32), c: u8, falling: bool) {
        let t = &self.theme;
        let color = if falling { t.accent } else { t.fg };
        let tile = mix(color, t.bg, 78);
        rect(lcd, x + 1, y + 1, CELL_W - 2, CELL_H - 2, tile);
        rect(lcd, x + 1, y + CELL_H - 3, CELL_W - 2, 2, color);
        let label_x = x + (CELL_W - char_cells(c) as i32 * CHAR_W) / 2;
        draw_char(lcd, &SMALL, label_x, y + 4, c, t.fg, tile);
    }

    fn clear_cell(&self, lcd: &mut Lcd, (x, y): (i32, i32)) {
        rect(lcd, x, y, CELL_W, CELL_H, self.theme.bg);
    }

    pub(super) fn draw_banner(&self, lcd: &mut Lcd, line: &str) {
        let t = &self.theme;
        let w = line.len() as i32 * CHAR_W;
        let (x, y) = ((MAIN - w) / 2, WELL_Y + 2 * CELL_H);
        rect(lcd, x - 8, y - 6, w + 16, 28, t.bg);
        rect(lcd, x - 8, y + 22, w + 16, 2, t.accent);
        text(lcd, x, y, line, t.fg, t.bg);
    }

    fn draw_downpour_score(&self, lcd: &mut Lcd) {
        let game = &self.downpour;
        let line = Text::<27>::format(format_args!("SCORE {}  LV {}  BEST {}", game.score(), game.level(), game.best()));
        text_cols(lcd, 2, INPUT_Y, line.as_str(), 27, self.theme.fg, self.theme.bg);
    }

    pub(super) fn downpour_act(&mut self, lcd: &mut Lcd, s: &mut Settings, action: Action) {
        match action {
            Action::Soft(0) => self.open_settings_at(lcd, s, Section::Keyer),
            Action::Soft(1) => {
                if self.downpour.next_set() {
                    self.draw(lcd, s);
                }
            }
            Action::Soft(2) => {
                match self.downpour.state() {
                    State::Running => self.downpour.pause(),
                    State::Paused => self.downpour.resume(self.now_ms),
                    State::Ready | State::Over => {
                        let seed = self.next_seed() ^ self.now_ms;
                        let chars = self.downpour.set().chars(self.letters.level, s.last_practice);
                        self.downpour.start(chars, seed, self.now_ms);
                    }
                }
                self.draw(lcd, s);
            }
            Action::Soft(3) => self.back(lcd, s),
            _ => {}
        }
    }

    pub(super) fn downpour_decoded(&mut self, lcd: &mut Lcd, decoded: Decoded) {
        let Decoded::Char(c) = decoded else { return };
        let Some(drop) = self.downpour.key(c, self.now_ms) else { return };
        let (x, y) = falling_at(drop);
        self.clear_cell(lcd, (x, y));
        rect(lcd, x + CELL_W / 2 - 4, y + CELL_H / 2 - 4, 8, 8, GOOD);
        self.draw_next_drop(lcd);
        // The next step redraws over the spark.
        self.spark = Some((x, y));
        self.draw_downpour_score(lcd);
    }

    fn draw_next_drop(&self, lcd: &mut Lcd) {
        if let Some(drop) = self.downpour.falling() {
            self.draw_tile(lcd, falling_at(drop), drop.c, true);
        }
    }

    pub(super) fn downpour_timeout(&mut self, lcd: &mut Lcd, s: &Settings, now_ms: u32) {
        let keying = !self.key_guard.quiet(now_ms);
        let event = self.downpour.step(now_ms, keying);
        if event == Event::Waited {
            return;
        }
        if let Some(at) = self.spark.take() {
            self.clear_cell(lcd, at);
        }
        match event {
            Event::Waited => {}
            Event::Fell { from } => {
                // Only the strip the tile left needs clearing, which keeps the fall from blinking.
                let (x, y) = falling_at(from);
                rect(lcd, x, y, CELL_W, STEP_H + 1, self.theme.bg);
                self.draw_next_drop(lcd);
            }
            Event::Landed { from } => {
                let (x, y) = falling_at(from);
                self.draw_tile(lcd, (x, y), from.c, false);
                rect(lcd, x + 1, y + 1, CELL_W - 2, 2, BAD);
                self.draw_next_drop(lcd);
            }
            Event::Over { .. } => self.draw(lcd, s),
        }
    }
}
