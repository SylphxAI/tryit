use super::*;
use puzzled_core::puzzle_play::{block_slide, pattern_match};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}
impl From<Direction> for block_slide::Direction {
    fn from(value: Direction) -> Self {
        match value {
            Direction::Up => Self::Up,
            Direction::Down => Self::Down,
            Direction::Left => Self::Left,
            Direction::Right => Self::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Domino {
    pub a: Cell,
    pub b: Cell,
    pub pa: i32,
    pub pb: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Board {
    Slide(Vec<(String, Direction)>),
    Path(Vec<Cell>),
    Pips(Vec<Domino>),
    Sets {
        selected: Vec<u32>,
        found: Vec<Vec<u32>>,
    },
    Search {
        first: Option<Cell>,
        found: Vec<String>,
    },
}

fn integer(value: &Value) -> i32 {
    value
        .as_i64()
        .and_then(|n| i32::try_from(n).ok())
        .unwrap_or_default()
}
fn position((row, col): Cell) -> Value {
    json!({"row":row,"col":col})
}

pub fn blocks(data: &Value, moves: &[(String, Direction)]) -> Vec<block_slide::Block> {
    let mut blocks: Vec<_> = items(&data["blocks"])
        .iter()
        .filter_map(|b| {
            Some(block_slide::Block {
                id: b["id"].as_str()?.into(),
                x: integer(&b["x"]),
                y: integer(&b["y"]),
                width: integer(&b["width"]),
                height: integer(&b["height"]),
                is_target: b["isTarget"] == true,
            })
        })
        .collect();
    for (id, dir) in moves {
        blocks = block_slide::move_block(&blocks, id, (*dir).into());
    }
    blocks
}

pub fn cards(data: &Value) -> Vec<pattern_match::Card> {
    use pattern_match::{Card, Color, Fill, Shape};
    items(&data["cards"])
        .iter()
        .filter_map(|card| {
            Some(Card {
                id: card["id"].as_u64()?.try_into().ok()?,
                count: card["count"].as_u64()?.try_into().ok()?,
                shape: match card["shape"].as_str()? {
                    "diamond" => Shape::Diamond,
                    "oval" => Shape::Oval,
                    "squiggle" => Shape::Squiggle,
                    _ => return None,
                },
                color: match card["color"].as_str()? {
                    "red" => Color::Red,
                    "green" => Color::Green,
                    "purple" => Color::Purple,
                    _ => return None,
                },
                fill: match card["fill"].as_str()? {
                    "solid" => Fill::Solid,
                    "striped" => Fill::Striped,
                    "empty" => Fill::Empty,
                    _ => return None,
                },
            })
        })
        .collect()
}

fn distance(a: Cell, b: Cell) -> usize {
    a.0.abs_diff(b.0) + a.1.abs_diff(b.1)
}

impl Board {
    pub fn new(game: Game) -> Self {
        match game {
            Game::BlockSlide => Self::Slide(Vec::new()),
            Game::PipPlace => Self::Pips(Vec::new()),
            Game::PatternMatch => Self::Sets {
                selected: Vec::new(),
                found: Vec::new(),
            },
            Game::WordSearch => Self::Search {
                first: None,
                found: Vec::new(),
            },
            _ => Self::Path(Vec::new()),
        }
    }

    pub(super) fn apply(&mut self, run: &Run, action: Action) -> Result<Finish, String> {
        let d = &run.data;
        match (self, action) {
            (Self::Slide(moves), Action::Move(id, dir)) => {
                let board = blocks(d, moves);
                if !block_slide::can_move(
                    &board,
                    &id,
                    dir.into(),
                    integer(&d["gridWidth"]),
                    integer(&d["gridHeight"]),
                ) {
                    return Err("That block cannot move there.".into());
                }
                moves.push((id.clone(), dir));
                let moved = block_slide::move_block(&board, &id, dir.into());
                Ok(
                    block_slide::is_win(&moved, integer(&d["exitX"]), integer(&d["exitY"]))
                        .then(|| (SubmissionStatus::Won, 1, json!({"moveCount": moves.len()}))),
                )
            }
            (Self::Path(path), Action::Tap(cell)) => {
                let clues = items(&d["clues"]);
                let clue = clues
                    .get(cell.0)
                    .and_then(|r| items(r).get(cell.1))
                    .ok_or("Choose a square on the board.")?;
                if path.last() == Some(&cell) {
                    path.pop();
                    return Ok(None);
                }
                if path.contains(&cell)
                    || path.last().is_some_and(|last| distance(*last, cell) != 1)
                {
                    return Err("Choose an unvisited square beside the end of the path.".into());
                }
                let expected = path.len() as u64 + 1;
                let value = clue.as_u64().unwrap_or_default();
                let next = clues
                    .iter()
                    .flat_map(items)
                    .filter_map(Value::as_u64)
                    .filter(|n| *n >= expected)
                    .min();
                if (value > 0 && value != expected) || (next == Some(expected) && value != expected)
                {
                    return Err("Follow the numbered clues at their indicated step.".into());
                }
                path.push(cell);
                Ok(None)
            }
            (Self::Path(path), Action::Check) => Ok(win(
                json!({"path":path.iter().copied().map(position).collect::<Vec<_>>()}),
            )),
            (Self::Pips(tiles), Action::Domino(a, b, pa, pb)) => {
                let in_board = |(r, c): Cell| r < dim(&d["rows"]) && c < dim(&d["cols"]);
                let max = integer(&d["maxPip"]);
                if !in_board(a)
                    || !in_board(b)
                    || distance(a, b) != 1
                    || !(0..=max).contains(&pa)
                    || !(0..=max).contains(&pb)
                {
                    return Err("Choose adjacent squares and pips from the tray.".into());
                }
                if tiles
                    .iter()
                    .any(|tile| [tile.a, tile.b].contains(&a) || [tile.a, tile.b].contains(&b))
                {
                    return Err("Those squares already contain a domino.".into());
                }
                tiles.push(Domino { a, b, pa, pb });
                Ok(None)
            }
            (Self::Pips(tiles), Action::Check) => Ok(win(
                json!({"tiles":tiles.iter().map(|t| json!({"a":position(t.a),"b":position(t.b),"pa":t.pa,"pb":t.pb})).collect::<Vec<_>>()}),
            )),
            (Self::Sets { selected, .. }, Action::Tile(i)) => {
                let card = cards(d)
                    .get(i)
                    .copied()
                    .ok_or("Choose a card from the board.")?;
                toggle(selected, card.id, 3)?;
                Ok(None)
            }
            (Self::Sets { selected, found }, Action::Check) => {
                let &[a, b, c] = selected.as_slice() else {
                    return Err("Select three cards.".into());
                };
                let board = cards(d);
                let get = |id| {
                    board
                        .iter()
                        .find(|card| card.id == id)
                        .ok_or("Choose a card from the board.")
                };
                if !pattern_match::is_valid_set(get(a)?, get(b)?, get(c)?) {
                    return Err("Those cards don't form a set.".into());
                }
                let mut set = vec![a, b, c];
                set.sort_unstable();
                if found.contains(&set) {
                    return Err("You already found that set.".into());
                }
                found.push(set);
                selected.clear();
                Ok(
                    (Some(found.len() as u64) == d["totalSets"].as_u64()).then(|| {
                        (
                            SubmissionStatus::Won,
                            1,
                            json!({"foundSets":found,"mistakes":0}),
                        )
                    }),
                )
            }
            (Self::Search { first, found }, Action::Tap(cell)) => {
                let grid = items(&d["grid"]);
                if grid
                    .get(cell.0)
                    .and_then(|row| items(row).get(cell.1))
                    .is_none()
                {
                    return Err("Choose a letter on the board.".into());
                }
                let Some(start) = *first else {
                    *first = Some(cell);
                    return Ok(None);
                };
                if start == cell {
                    *first = None;
                    return Ok(None);
                }
                let word = trace(grid, start, cell).ok_or("Select two ends on a straight line.")?;
                let reverse: String = word.chars().rev().collect();
                let target = strings(&d["words"])
                    .into_iter()
                    .find(|target| {
                        target.eq_ignore_ascii_case(&word) || target.eq_ignore_ascii_case(&reverse)
                    })
                    .ok_or("No target word on that line. Tap the first letter again to clear.")?;
                if found.contains(&target) {
                    return Err("You already found that word.".into());
                }
                found.push(target);
                *first = None;
                Ok((found.len() == items(&d["words"]).len())
                    .then(|| (SubmissionStatus::Won, 1, json!({"foundWords":found}))))
            }
            _ => Err("Use the board controls.".into()),
        }
    }
}

fn trace(grid: &[Value], first: Cell, last: Cell) -> Option<String> {
    let dr = last.0 as isize - first.0 as isize;
    let dc = last.1 as isize - first.1 as isize;
    if dr != 0 && dc != 0 && dr.abs() != dc.abs() {
        return None;
    }
    (0..=dr.abs().max(dc.abs()))
        .map(|i| {
            let row = first.0.checked_add_signed(dr.signum() * i)?;
            let col = first.1.checked_add_signed(dc.signum() * i)?;
            grid.get(row)
                .and_then(|r| items(r).get(col))
                .and_then(Value::as_str)
        })
        .collect::<Option<Vec<_>>>()
        .map(|letters| letters.concat())
}
