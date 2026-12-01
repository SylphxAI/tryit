use super::*;
use crate::boards::{Action, Direction, blocks, items, strings};
use puzzled_core::puzzle_play::block_slide;
use std::collections::{HashSet, VecDeque};

type Test = Result<(), Box<dyn std::error::Error>>;
fn coord(v: &Value) -> (usize, usize) {
    (
        v["row"].as_u64().unwrap_or_default() as usize,
        v["col"].as_u64().unwrap_or_default() as usize,
    )
}

#[test]
fn all_nineteen_finish_via_player_actions_resume_and_share_without_answers() -> Test {
    assert_eq!(
        Game::ALL.map(Game::slug).as_slice(),
        puzzled_core::puzzle_play::game_slugs::all_game_slugs()
    );
    let mut journal = Journal::default();
    for game in Game::ALL {
        let mut run = journal
            .open(day(), game)
            .map_err(|e| format!("{} open: {e}", game.slug()))?;
        let actions = solution_actions(&run)?;
        assert!(!actions.is_empty(), "{} has no actions", game.slug());
        let invalid = if game.guess_field().is_some() {
            run.guess("!invalid")
        } else {
            run.apply(Action::Tap((999, 999)))
        };
        assert!(invalid.is_err(), "{} accepted an invalid move", game.slug());
        assert!(run.share_text().is_none());
        for (i, action) in actions.into_iter().enumerate() {
            apply(&mut run, action).map_err(|e| format!("{} action {i}: {e}", game.slug()))?;
            if i == 0 {
                journal.save(&run);
                let encoded = serde_json::to_vec(&journal)?;
                let decoded: Journal = serde_json::from_slice(&encoded)?;
                let restored = decoded.open(day(), game)?;
                assert_eq!(run.draft, restored.draft, "{} resume", game.slug());
                run = restored;
            }
        }
        assert!(
            run.result().is_some_and(|r| r.won),
            "{} did not win",
            game.slug()
        );
        let share = run.share_text().ok_or("missing share")?;
        assert!(share.contains(game.title()));
        let last = share.lines().skip(2).collect::<Vec<_>>().join("\n");
        assert!(
            last.chars().all(|c| "🟩🟨⬛\n".contains(c)),
            "{} leaks puzzle content",
            game.slug()
        );
        journal.save(&run);
        assert_eq!(journal.streak(day()), 1);
    }
    Ok(())
}

#[derive(Clone)]
enum Input {
    Board(Action),
    Value(usize, usize, u8),
    Guess(String),
    Check,
}
impl From<Action> for Input {
    fn from(a: Action) -> Self {
        Self::Board(a)
    }
}
fn apply(run: &mut Run, input: Input) -> Result<(), String> {
    match input {
        Input::Board(a) => run.apply(a),
        Input::Value(r, c, n) => {
            run.edit(r, c, Some(n));
            Ok(())
        }
        Input::Guess(s) => run.guess(&s),
        Input::Check => run.check(),
    }
}
fn solution_actions(run: &Run) -> Result<Vec<Input>, Box<dyn std::error::Error>> {
    let s = &run.solution;
    let d = &run.data;
    let mut result = Vec::new();
    let add = |result: &mut Vec<Input>, action| result.push(Input::Board(action));
    match run.game {
        Game::Five | Game::Arithmo => result.push(Input::Guess(
            s[run.game.guess_field().ok_or("field")?]
                .as_str()
                .ok_or("answer")?
                .into(),
        )),
        Game::Sudoku | Game::KillerSudoku | Game::Duo => {
            for (r, row) in items(&s["grid"]).iter().enumerate() {
                for (c, v) in items(row).iter().enumerate() {
                    let n = v.as_u64().unwrap_or_else(|| if v == "sun" { 1 } else { 2 }) as u8;
                    if run.givens[r][c].is_none() {
                        result.push(Input::Value(r, c, n));
                    }
                }
            }
            result.push(Input::Check);
        }
        Game::Crowns => {
            for v in items(&s["queens"]) {
                result.push(Input::Value(
                    v[0].as_u64().ok_or("row")? as usize,
                    v[1].as_u64().ok_or("col")? as usize,
                    1,
                ));
            }
            result.push(Input::Check);
        }
        Game::Crossword | Game::Nonogram => {
            for (r, row) in items(&s["grid"]).iter().enumerate() {
                for (c, v) in items(row).iter().enumerate() {
                    if run.game == Game::Crossword {
                        add(
                            &mut result,
                            Action::Entry(Some((r, c)), v.as_str().ok_or("letter")?.into()),
                        );
                    } else if v == true {
                        add(&mut result, Action::Tap((r, c)));
                    }
                }
            }
            add(&mut result, Action::Check);
        }
        Game::WordGroups => {
            let tiles = strings(&d["words"]);
            for category in items(&s["categories"]) {
                for word in strings(&category["words"]) {
                    add(
                        &mut result,
                        Action::Tile(
                            tiles
                                .iter()
                                .position(|v| v == &word)
                                .ok_or("missing group tile")?,
                        ),
                    );
                }
                add(&mut result, Action::Check);
            }
        }
        Game::WordHive | Game::WordLadder | Game::WordBox | Game::QuadWords => {
            let words = match run.game {
                Game::WordHive => strings(&s["validWords"]),
                Game::WordLadder => strings(&s["path"]).into_iter().skip(1).collect(),
                _ => strings(&s["words"]),
            };
            let count = if run.game == Game::WordHive {
                2
            } else {
                words.len()
            };
            for word in words.into_iter().take(count) {
                add(&mut result, Action::Entry(None, word));
            }
            if run.game != Game::QuadWords {
                add(&mut result, Action::Check);
            }
        }
        Game::Cryptogram => {
            let letters: BTreeSet<_> = d["encryptedText"]
                .as_str()
                .ok_or("cipher")?
                .chars()
                .filter(char::is_ascii_uppercase)
                .collect();
            for ch in letters {
                let key = ch.to_string();
                add(
                    &mut result,
                    Action::Map(
                        key.clone(),
                        s["reverseCipher"][key].as_str().ok_or("cipher map")?.into(),
                    ),
                );
            }
            add(&mut result, Action::Check);
        }
        Game::BlockSlide => result = slide_actions(d)?.into_iter().map(Input::from).collect(),
        Game::PatternMatch => {
            for set in items(&s["validSets"]) {
                for id in items(set) {
                    let i = items(&d["cards"])
                        .iter()
                        .position(|card| card["id"] == *id)
                        .ok_or("card missing")?;
                    add(&mut result, Action::Tile(i));
                }
                add(&mut result, Action::Check);
            }
        }
        Game::NumberPath => {
            for pos in items(&s["path"]) {
                add(&mut result, Action::Tap(coord(pos)));
            }
            add(&mut result, Action::Check);
        }
        Game::PipPlace => {
            for pair in items(&s["tiles"]) {
                add(
                    &mut result,
                    Action::Domino(
                        coord(&pair["a"]),
                        coord(&pair["b"]),
                        pair["pa"].as_i64().ok_or("first pip")? as i32,
                        pair["pb"].as_i64().ok_or("second pip")? as i32,
                    ),
                );
            }
            add(&mut result, Action::Check);
        }
        Game::WordSearch => {
            let grid = items(&d["grid"]);
            for target in strings(&d["words"]) {
                let (a, b) = find_word(grid, &target).ok_or("word absent from grid")?;
                add(&mut result, Action::Tap(a));
                add(&mut result, Action::Tap(b));
            }
        }
    }
    Ok(result)
}
fn find_word(grid: &[Value], target: &str) -> Option<(crate::boards::Cell, crate::boards::Cell)> {
    for (r, row) in grid.iter().enumerate() {
        for c in 0..items(row).len() {
            for dr in -1..=1 {
                for dc in -1..=1 {
                    if dr == 0 && dc == 0 {
                        continue;
                    }
                    let line: Option<Vec<_>> = target
                        .chars()
                        .enumerate()
                        .map(|(i, ch)| {
                            let rr = r.checked_add_signed(dr * i as isize)?;
                            let cc = c.checked_add_signed(dc * i as isize)?;
                            let got = items(grid.get(rr)?).get(cc)?.as_str()?.chars().next()?;
                            got.eq_ignore_ascii_case(&ch).then_some((rr, cc))
                        })
                        .collect();
                    if let Some(end) = line.and_then(|v| v.last().copied()) {
                        return Some(((r, c), end));
                    }
                }
            }
        }
    }
    None
}
fn slide_actions(data: &Value) -> Result<Vec<Action>, Box<dyn std::error::Error>> {
    let initial = blocks(data, &[]);
    let value = |k: &str| data[k].as_i64().unwrap_or_default() as i32;
    let mut seen = HashSet::from([block_slide::serialize_state(&initial)]);
    let mut todo = VecDeque::from([(initial, Vec::new())]);
    while let Some((board, moves)) = todo.pop_front() {
        if block_slide::is_win(&board, value("exitX"), value("exitY")) {
            return Ok(moves);
        }
        for block in &board {
            for dir in [
                Direction::Left,
                Direction::Right,
                Direction::Up,
                Direction::Down,
            ] {
                if !block_slide::can_move(
                    &board,
                    &block.id,
                    dir.into(),
                    value("gridWidth"),
                    value("gridHeight"),
                ) {
                    continue;
                }
                let next = block_slide::move_block(&board, &block.id, dir.into());
                if seen.insert(block_slide::serialize_state(&next)) {
                    let mut trail = moves.clone();
                    trail.push(Action::Move(block.id.clone(), dir));
                    todo.push_back((next, trail));
                }
            }
        }
    }
    Err("no slide solution".into())
}

#[test]
fn cached_ranked_finish_waits_for_server_and_does_not_inflate_local_streak() -> Test {
    let mut journal = Journal::default();
    let response = json!({"gameSlug":"word-guess","puzzleDate":day().to_string(),"puzzleId":"fixture-1","canPlay":true,"puzzleDataJson":"{\"wordLength\":5,\"maxAttempts\":6}"});
    let mut run = journal.open_daily(day(), Game::Five, response)?;
    assert!(run.guess("CRANE").is_err());
    run.with_feedback(json!({"tiles":vec!["correct"; 5]}), |run| {
        run.guess("CRANE")
    })?;
    assert!(run.result().is_none());
    assert!(run.share_text().is_none());
    assert_eq!(
        run.pending().ok_or("missing queue")?["puzzleId"],
        "fixture-1"
    );
    journal.save(&run);
    let mut cached = journal
        .cached(day(), Game::Five)
        .ok_or("missing cached daily")?;
    assert_eq!(cached.pending(), run.pending());
    cached.accept_finish(json!({"valid":true,"status":"won","score":100}))?;
    journal.save(&cached);
    assert_eq!(journal.streak(day()), 0);
    assert!(cached.share_text().is_some());
    Ok(())
}
