//! ECHO: listen to the sequence, then key it back.

use pocketcw_logic::{
    decoder::Decoded,
    downpour,
    echo::{Answer, MAX_LEN, State},
    input::Action,
    player::Keying,
    settings::Settings,
};

use super::{Play, Ui, char_cells, draw_char, footer::INPUT_Y, settings::Section};
use crate::fonts::SMALL;
use crate::gfx::{CHAR_W, mix, rect, text_cols, tiny};
use crate::lcd::Lcd;
use crate::text::Text;
use crate::theme::{BAD, GOOD, MAIN};

const PER_ROW: usize = 12;
const CELL_W: i32 = 22;
const CELL_H: i32 = 26;
const GRID_X: i32 = (MAIN - PER_ROW as i32 * CELL_W) / 2;
const GRID_Y: i32 = 30;
const WRONG_Y: i32 = GRID_Y + (MAX_LEN.div_ceil(PER_ROW)) as i32 * CELL_H + 6;
const _: () = assert!(WRONG_Y + 12 < INPUT_Y);
/// Silence before the first round, and between your answer and the next one.
const START_MS: u32 = 600;
const ROUND_MS: u32 = 1200;

/// The state the softkeys and the best score go by.
pub(super) fn game_state(state: State) -> downpour::State {
    match state {
        State::Ready => downpour::State::Ready,
        State::Playing | State::Answering => downpour::State::Running,
        State::Paused => downpour::State::Paused,
        State::Over => downpour::State::Over,
    }
}

impl Ui {
    pub(super) fn draw_echo(&mut self, lcd: &mut Lcd, s: &Settings) {
        self.header(lcd, s, "ECHO", &[]);
        let state = self.echo.state();
        self.draw_game_keys(lcd, game_state(state));
        self.draw_echo_cells(lcd);
        self.draw_echo_score(lcd);
        let chars = match state {
            State::Ready | State::Over => self.echo.set().chars(self.letters.level, s.last_practice),
            _ => self.echo.chars(),
        };
        self.draw_game_chars(lcd, self.echo.set(), chars);
        match state {
            State::Ready => self.draw_banner(lcd, "F3 TO START"),
            State::Paused => self.draw_banner(lcd, "PAUSED"),
            _ => {}
        }
    }

    /// One cell per character: blank until you key it, and all shown once the game is over.
    fn draw_echo_cells(&self, lcd: &mut Lcd) {
        let t = &self.theme;
        let game = &self.echo;
        let over = game.state() == State::Over;
        for (i, &c) in game.sequence().iter().enumerate() {
            let x = GRID_X + (i % PER_ROW) as i32 * CELL_W;
            let y = GRID_Y + (i / PER_ROW) as i32 * CELL_H;
            let color = if i < game.got() {
                GOOD
            } else if over && i == game.got() {
                BAD
            } else {
                t.muted
            };
            let tile = mix(color, t.bg, 80);
            rect(lcd, x + 1, y, CELL_W - 2, CELL_H - 3, tile);
            rect(lcd, x + 1, y + CELL_H - 5, CELL_W - 2, 2, color);
            if i < game.got() || over {
                draw_char(lcd, &SMALL, x + (CELL_W - char_cells(c) as i32 * CHAR_W) / 2, y + 3, c, t.fg, tile);
            }
        }
        if over {
            let line = match (game.wrong(), game.sequence().get(game.got())) {
                (Some(keyed), Some(&wanted)) => Text::<38>::format(format_args!(
                    "GAME OVER: YOU KEYED {} FOR {}",
                    pocketcw_logic::morse::text(&keyed),
                    pocketcw_logic::morse::text(&wanted)
                )),
                _ => Text::format(format_args!("YOU GOT THE WHOLE SEQUENCE")),
            };
            tiny(lcd, 2, WRONG_Y, line.as_str(), t.fg, t.bg);
        }
    }

    fn draw_echo_score(&self, lcd: &mut Lcd) {
        let line = Text::<27>::format(format_args!("SCORE {}  BEST {}", self.echo.score(), self.echo.best()));
        text_cols(lcd, 2, INPUT_Y, line.as_str(), 20, self.theme.fg, self.theme.bg);
    }

    fn send_echo(&mut self, s: &Settings, delay_ms: u32) {
        let (wpm, effective) = s.receive_speed(s.wpm);
        let keying = Keying { wpm, effective, fist: 0 };
        let seed = self.next_seed();
        self.play = Some(Play { text: self.echo.text(), keying, seed, delay_ms, pitch_hz: s.tone_hz, transmit: false });
    }

    pub(super) fn echo_act(&mut self, lcd: &mut Lcd, s: &mut Settings, action: Action) {
        match action {
            Action::Soft(0) => self.open_settings_at(lcd, s, Section::Receive),
            Action::Soft(1) => {
                if self.echo.next_set() {
                    self.draw(lcd, s);
                }
            }
            Action::Soft(2) => {
                match self.echo.state() {
                    State::Playing | State::Answering => {
                        self.echo.pause();
                        self.stop_players();
                    }
                    State::Paused => {
                        self.echo.resume();
                        self.send_echo(s, START_MS);
                    }
                    State::Ready | State::Over => {
                        let seed = self.next_seed() ^ self.now_ms;
                        let chars = self.echo.set().chars(self.letters.level, s.last_practice);
                        self.echo.start(chars, seed);
                        self.send_echo(s, START_MS);
                    }
                }
                self.draw(lcd, s);
            }
            Action::Soft(3) => self.back(lcd, s),
            _ => {}
        }
    }

    pub(super) fn echo_played(&mut self, lcd: &mut Lcd) {
        self.echo.played();
        self.draw_badge(lcd, false);
    }

    pub(super) fn echo_decoded(&mut self, lcd: &mut Lcd, s: &Settings, decoded: Decoded) {
        let Decoded::Char(c) = decoded else { return };
        match self.echo.key(c) {
            None => {}
            Some(Answer::Right) => self.draw_echo_cells(lcd),
            Some(Answer::Round) => {
                self.send_echo(s, ROUND_MS);
                self.draw(lcd, s);
            }
            Some(Answer::Wrong | Answer::Done) => self.draw(lcd, s),
        }
    }
}
