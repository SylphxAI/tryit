//! Touch-board progress. It contains only player inputs; board generation and
//! final verdicts stay in puzzled-core (never persisted with the journal).
mod spatial;
mod words;

use crate::practice::{Game, Mark, Run};
use puzzled_core::puzzle_play::scoring::SubmissionStatus;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub type Cell = (usize, usize);
type Finish = Option<(SubmissionStatus, u32, Value)>;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub enum Progress {
    #[default]
    Base,
    Grid(Grid),
    Words(Vec<String>),
    Quad(Vec<(String, Vec<Vec<Mark>>)>),
    Groups(Groups),
    Cipher(Cipher),
    Spatial(spatial::Board),
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Grid {
    Crossword(Vec<Vec<String>>),
    Nonogram(Vec<Vec<u8>>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Groups {
    pub selected: Vec<usize>,
    pub solved: Vec<(String, Vec<String>)>,
    pub mistakes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Cipher {
    pub letters: BTreeMap<String, String>,
    pub hints: Vec<String>,
}

#[derive(Clone, Debug)]
pub enum Action {
    Tap(Cell),
    Tile(usize),
    Entry(Option<Cell>, String),
    Map(String, String),
    Move(String, spatial::Direction),
    Domino(Cell, Cell, i32, i32),
    Check,
    Hint,
    Clear,
}

pub use spatial::{Board as Spatial, Direction, blocks, cards};

pub fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

pub fn strings(value: &Value) -> Vec<String> {
    items(value)
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn dim(value: &Value) -> usize {
    value
        .as_u64()
        .filter(|n| (1..=25).contains(n))
        .unwrap_or_default() as usize
}

fn win(payload: Value) -> Finish {
    Some((SubmissionStatus::Won, 1, payload))
}

fn letter(value: &str) -> bool {
    value.len() == 1 && value.as_bytes()[0].is_ascii_uppercase()
}

impl Progress {
    pub fn new(game: Game, data: &Value) -> Self {
        match game {
            Game::Crossword => Self::Grid(Grid::Crossword(
                items(&data["grid"])
                    .iter()
                    .map(|r| vec![String::new(); items(r).len()])
                    .collect(),
            )),
            Game::Nonogram => Self::Grid(Grid::Nonogram(vec![
                vec![0; dim(&data["width"])];
                dim(&data["height"])
            ])),
            Game::QuadWords => Self::Quad(Vec::new()),
            Game::WordGroups => Self::Groups(Groups::default()),
            Game::Cryptogram => Self::Cipher(Cipher::default()),
            Game::WordLadder => {
                Self::Words(vec![data["startWord"].as_str().unwrap_or_default().into()])
            }
            Game::WordHive | Game::WordBox => Self::Words(Vec::new()),
            Game::BlockSlide
            | Game::NumberPath
            | Game::PipPlace
            | Game::PatternMatch
            | Game::WordSearch => Self::Spatial(spatial::Board::new(game)),
            _ => Self::Base,
        }
    }

    pub fn apply(&mut self, run: &Run, action: Action) -> Result<Finish, String> {
        if matches!(action, Action::Clear) {
            if let Self::Cipher(cipher) = self {
                cipher.letters.retain(|key, _| cipher.hints.contains(key));
            } else if let Self::Groups(groups) = self {
                groups.selected.clear();
            } else if let Self::Quad(_) = self {
                // Graded guesses cannot be erased with Clear.
            } else {
                *self = Self::new(run.game, &run.data);
            }
            return Ok(None);
        }
        match self {
            Self::Grid(Grid::Crossword(grid)) => match action {
                Action::Entry(Some((row, col)), value) => {
                    let cell = grid
                        .get_mut(row)
                        .and_then(|r| r.get_mut(col))
                        .ok_or("Choose a square first.")?;
                    let value = value.trim().to_ascii_uppercase();
                    if !value.is_empty() && !letter(&value) {
                        return Err("Enter one letter.".into());
                    }
                    *cell = value;
                    Ok(None)
                }
                Action::Check => Ok(win(json!({"finalGrid": grid}))),
                _ => Err("Choose a square first.".into()),
            },
            Self::Grid(Grid::Nonogram(grid)) => match action {
                Action::Tap((row, col)) => {
                    let cell = grid
                        .get_mut(row)
                        .and_then(|r| r.get_mut(col))
                        .ok_or("Choose a square on the board.")?;
                    *cell = (*cell + 1) % 3;
                    Ok(None)
                }
                Action::Check => {
                    let filled: Vec<Vec<bool>> = grid
                        .iter()
                        .map(|r| r.iter().map(|v| *v == 1).collect())
                        .collect();
                    Ok(win(json!({"finalGrid": filled, "errors": 0})))
                }
                _ => Err("Tap a square to shade or cross it out.".into()),
            },
            Self::Words(words) => words::chain(words, run, action),
            Self::Quad(guesses) => words::quad(guesses, run, action),
            Self::Groups(groups) => groups.apply(run, action),
            Self::Cipher(cipher) => cipher.apply(run, action),
            Self::Spatial(board) => board.apply(run, action),
            Self::Base => Err("Use the board controls.".into()),
        }
    }
}

fn toggle<T: PartialEq>(items: &mut Vec<T>, item: T, max: usize) -> Result<(), String> {
    if let Some(index) = items.iter().position(|v| *v == item) {
        items.remove(index);
    } else if items.len() < max {
        items.push(item);
    } else {
        return Err("Clear a selection before adding another tile.".into());
    }
    Ok(())
}
