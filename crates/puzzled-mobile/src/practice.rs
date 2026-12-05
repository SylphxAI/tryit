#![forbid(unsafe_code)]
//! Offline practice has a separate seed namespace, drafts, and results. Its
//! verdicts are local only: they cannot consume a free pick or award a daily finish.

use crate::boards::Progress;
use chrono::NaiveDate;
use puzzled_core::gamification::personal_streak::compute_personal_streak;
use puzzled_core::puzzle_play::application::{
    guess_grading::grade_guess,
    guess_grading::guess_limit,
    practice::practice_internal_seed,
    submission_validation::validate_submission,
    submission_validation::{SubmissionEnvelope, SubmissionVerdict},
};
use puzzled_core::puzzle_play::{
    crossword_generate::client_safe_puzzle_data,
    crossword_v2::generate_crossword_puzzle_v2,
    generate::{generate_seeded, nonogram::generate_line_solvable, served_payload},
    scoring::SubmissionStatus,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

macro_rules! catalog {
    ($( $game:ident, $slug:literal, $title:literal, $rule:literal; )+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum Game { $( $game ),+ }
        impl Game {
            pub const ALL: [Self; 19] = [$( Self::$game ),+];
            pub const fn slug(self) -> &'static str { match self { $(Self::$game => $slug),+ } }
            pub const fn title(self) -> &'static str { match self { $(Self::$game => $title),+ } }
            pub const fn rule(self) -> &'static str { match self { $(Self::$game => $rule),+ } }
        }
    };
}

catalog! {
   Five, "word-guess", "Five", "Guess the five-letter word.";
   WordGroups, "word-groups", "Word Groups", "Find four groups of four related words.";
   WordHive, "word-hive", "Word Hive", "Make words using the centre letter every time.";
   Crossword, "crossword", "Crossword", "Use the clues to fill in words across and down.";
   Sudoku, "sudoku", "Sudoku", "Use each number once per row, column and box.";
   Nonogram, "nonogram", "Nonogram", "Shade the runs of squares shown by the clues.";
   WordLadder, "word-ladder", "Word Ladder", "Change one letter at a time to reach the target word.";
   Arithmo, "arithmo", "Arithmo", "Find the eight-character equation.";
   PatternMatch, "pattern-match", "Pattern Match", "Find triples whose features are each all alike or all different.";
   BlockSlide, "block-slide", "Block Slide", "Slide the marked block to the exit.";
   Crowns, "crowns", "Crowns", "Place one crown in each row, column and region. Crowns cannot touch.";
   Duo, "duo", "Duo", "Balance suns and moons. No three alike in a row.";
   WordBox, "word-box", "Word Box", "Chain words around the box without using the same side twice in a row.";
   QuadWords, "quad-words", "Quad Words", "Every guess plays on all four boards. Solve all four in nine guesses.";
   KillerSudoku, "killer-sudoku", "Killer Sudoku", "Fill the grid. Numbers in each cage add up to its clue without repeats.";
   Cryptogram, "cryptogram", "Cryptogram", "Replace each cipher letter to reveal the quote.";
   WordSearch, "word-search", "Word Search", "Tap both ends of a word in the grid to find it.";
   NumberPath, "number-path", "Number Path", "Visit every square once in a continuous path, passing the numbers in order.";
   PipPlace, "pip-place", "Pip Place", "Cover the board with dominoes and satisfy all region clues.";
}

impl Game {
    pub const fn guess_field(self) -> Option<&'static str> {
        match self {
            Self::Five => Some("word"),
            Self::Arithmo => Some("equation"),
            _ => None,
        }
    }

    pub const fn uses_base_board(self) -> bool {
        matches!(
            self,
            Self::Five
                | Self::Arithmo
                | Self::Sudoku
                | Self::Duo
                | Self::Crowns
                | Self::KillerSudoku
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    Absent,
    Present,
    Correct,
}

impl Mark {
    pub const fn emoji(self) -> &'static str {
        match self {
            Self::Absent => "⬛",
            Self::Present => "🟨",
            Self::Correct => "🟩",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Absent => "not present",
            Self::Present => "wrong position",
            Self::Correct => "correct position",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Guess {
    pub text: String,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Draft {
    grid: Vec<Vec<Option<u8>>>,
    undo: Vec<Vec<Vec<Option<u8>>>>,
    guesses: Vec<Guess>,
    result: Option<ResultCard>,
    #[serde(default)]
    pending: Option<Value>,
    #[serde(default)]
    time_ms: Option<u64>,
    #[serde(default)]
    notes: Vec<Vec<u16>>,
    #[serde(default)]
    progress: Progress,
    #[serde(default)]
    moves: Vec<Progress>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultCard {
    pub won: bool,
    pub score: u32,
}

#[derive(Default, Deserialize, Serialize)]
pub struct Journal {
    drafts: BTreeMap<String, Draft>,
    win_days: BTreeSet<NaiveDate>,
    #[serde(default)]
    daily: BTreeMap<String, DailyDraft>,
}

impl Journal {
    pub fn streak(&self, day: NaiveDate) -> u32 {
        let days: Vec<_> = self.win_days.range(..=day).copied().collect();
        compute_personal_streak(day, &days, &[]).current_streak
    }

    fn key(day: NaiveDate, game: Game) -> String {
        format!("{day}/{}", game.slug())
    }

    pub fn has_practice(&self, day: NaiveDate, game: Game) -> bool {
        self.drafts.contains_key(&Self::key(day, game))
    }

    pub fn has_daily(&self, day: NaiveDate, game: Game) -> bool {
        self.daily.contains_key(&Self::key(day, game))
    }

    pub fn daily_count(&self, day: NaiveDate) -> u8 {
        (Game::ALL
            .into_iter()
            .filter(|&game| self.has_daily(day, game))
            .count()
            .min(3)) as u8
    }

    pub fn completion(&self, day: NaiveDate, game: Game) -> Option<(bool, Option<u64>)> {
        let draft = &self.daily.get(&Self::key(day, game))?.draft;
        Some((draft.result.as_ref()?.won, draft.time_ms))
    }

    #[cfg(test)]
    pub fn played(&self, day: NaiveDate, game: Game) -> Option<bool> {
        Some(self.drafts.get(&Self::key(day, game))?.result.as_ref()?.won)
    }

    pub fn open(&self, day: NaiveDate, game: Game) -> Result<Run, String> {
        let mut run = Run::new(day, game)?;
        if let Some(draft) = self.drafts.get(&Self::key(day, game)) {
            run.draft = draft.clone();
        }
        Ok(run)
    }

    pub fn cached(&self, day: NaiveDate, game: Game) -> Option<Run> {
        let cached = self.daily.get(&Self::key(day, game))?;
        self.open_daily(day, game, cached.response.clone()).ok()
    }

    pub fn open_daily(
        &self,
        day: NaiveDate,
        game: Game,
        mut response: Value,
    ) -> Result<Run, String> {
        if response["puzzleDate"].as_str() != Some(day.to_string().as_str())
            || response["gameSlug"].as_str() != Some(game.slug())
            || (response["canPlay"] != true && response["hasCompleted"] != true)
            || response["stub"] == true
        {
            return Err("This daily board isn't available to play.".into());
        }
        let data = serde_json::from_str(
            response["puzzleDataJson"]
                .as_str()
                .ok_or("No daily board returned.")?,
        )
        .map_err(|_| "Invalid daily board.")?;
        // Daily drafts store only what GetDaily was allowed to serve, not any reveal.
        if let Some(fields) = response.as_object_mut() {
            fields.retain(|key, _| {
                matches!(
                    key.as_str(),
                    "gameSlug"
                        | "puzzleDate"
                        | "puzzleId"
                        | "difficulty"
                        | "puzzleDataJson"
                        | "canPlay"
                        | "hasCompleted"
                        | "completedSession"
                )
            });
        }
        let mut run = Run::from_data(
            day,
            game,
            Value::Null,
            Value::Null,
            data,
            Some(response.clone()),
        )?;
        if let Some(cached) = self.daily.get(&Self::key(day, game))
            && cached.response["puzzleId"] == response["puzzleId"]
            && cached.response["puzzleDataJson"] == response["puzzleDataJson"]
        {
            run.draft = cached.draft.clone();
        }
        if response["hasCompleted"] == true {
            let result = &response["completedSession"];
            run.draft.result = Some(ResultCard {
                won: result["status"] == "won",
                score: result["score"].as_u64().unwrap_or_default() as u32,
            });
            run.draft.pending = None;
            run.draft.time_ms = completion_time(result);
        }
        Ok(run)
    }

    pub fn save(&mut self, run: &Run) {
        if let Some(response) = &run.daily {
            let prefix = format!("{}/", run.day);
            self.daily.retain(|key, _| key.starts_with(&prefix));
            self.daily.insert(
                Self::key(run.day, run.game),
                DailyDraft {
                    response: response.clone(),
                    draft: run.draft.clone(),
                },
            );
            return;
        }
        if run.result().is_some_and(|result| result.won) {
            self.win_days.insert(run.day);
        }
        // Older local boards can be regenerated; keep only today's/opened day drafts.
        let prefix = format!("{}/", run.day);
        self.drafts.retain(|key, _| key.starts_with(&prefix));
        self.drafts
            .insert(Self::key(run.day, run.game), run.draft.clone());
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct DailyDraft {
    response: Value,
    draft: Draft,
}

pub struct Run {
    pub game: Game,
    pub day: NaiveDate,
    puzzle: Value,
    solution: Value,
    daily: Option<Value>,
    feedback: Option<Value>,
    pub data: Value,
    pub givens: Vec<Vec<Option<u8>>>,
    pub regions: Vec<Vec<u8>>,
    draft: Draft,
}

impl Run {
    fn new(day: NaiveDate, game: Game) -> Result<Self, String> {
        let seed = practice_internal_seed(game.slug(), i64::from(day.to_epoch_days()).max(1));
        let (puzzle, solution) = match game {
            Game::Crossword => generate_crossword_puzzle_v2(seed),
            Game::Nonogram => generate_line_solvable(seed, Some("easy"))?,
            _ => generate_seeded(game.slug(), seed, Some("easy"))?,
        };
        let data = client_safe_puzzle_data(served_payload(game.slug(), &puzzle, &solution));
        Self::from_data(day, game, puzzle, solution, data, None)
    }

    fn from_data(
        day: NaiveDate,
        game: Game,
        puzzle: Value,
        solution: Value,
        data: Value,
        daily: Option<Value>,
    ) -> Result<Self, String> {
        let givens = match game {
            Game::Sudoku | Game::KillerSudoku => {
                serde_json::from_value(data["grid"].clone()).map_err(|e| e.to_string())?
            }
            Game::Duo => {
                serde_json::from_value::<Vec<Vec<Option<String>>>>(data["initialGrid"].clone())
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .map(|row| {
                        row.into_iter()
                            .map(|cell| match cell.as_deref() {
                                Some("sun") => Some(1),
                                Some("moon") => Some(2),
                                _ => None,
                            })
                            .collect()
                    })
                    .collect()
            }
            Game::Crowns => {
                let size = data["size"]
                    .as_u64()
                    .filter(|n| (1..=9).contains(n))
                    .ok_or("invalid Crowns size")? as usize;
                vec![vec![None; size]; size]
            }
            _ => Vec::new(),
        };
        let regions = if game == Game::Crowns {
            serde_json::from_value(data["regions"].clone()).map_err(|e| e.to_string())?
        } else if game == Game::KillerSudoku {
            let mut ids = vec![vec![0; 9]; 9];
            for (id, cage) in crate::boards::items(&data["cages"]).iter().enumerate() {
                for cell in crate::boards::items(&cage["cells"]) {
                    if let (Some(row), Some(col)) = (cell[0].as_u64(), cell[1].as_u64())
                        && let Some(slot) = ids
                            .get_mut(row as usize)
                            .and_then(|r| r.get_mut(col as usize))
                    {
                        *slot = id as u8;
                    }
                }
            }
            ids
        } else {
            Vec::new()
        };
        let draft = Draft {
            grid: givens.clone(),
            progress: Progress::new(game, &data),
            ..Default::default()
        };
        Ok(Self {
            game,
            day,
            puzzle,
            solution,
            daily,
            feedback: None,
            data,
            givens,
            regions,
            draft,
        })
    }

    pub fn is_daily(&self) -> bool {
        self.daily.is_some()
    }
    pub fn pending(&self) -> Option<&Value> {
        self.draft.pending.as_ref()
    }
    fn request(&self) -> Option<Value> {
        let daily = self.daily.as_ref()?;
        let mut out = json!({"gameSlug":self.game.slug(),"puzzleDate":self.day.to_string(),"difficulty":daily["difficulty"].as_str().unwrap_or_default()});
        if let Some(id) = daily["puzzleId"].as_str() {
            out["puzzleId"] = json!(id);
        }
        Some(out)
    }
    pub fn ranked_guess(&self, text: &str) -> Option<Value> {
        let mut request = self.request()?;
        let field = self.game.guess_field()?;
        request["guessJson"] = json!(json!({(field):text.trim().to_ascii_uppercase()}).to_string());
        Some(request)
    }
    pub fn rank_action(&self, action: &crate::boards::Action) -> Option<Value> {
        use crate::boards::Action;
        let mut request = self.request()?;
        let guess = match (self.progress(), action) {
            (Progress::Quad(_), Action::Entry(_, word))
            | (Progress::Words(_), Action::Entry(_, word))
                if matches!(self.game, Game::QuadWords | Game::WordHive) =>
            {
                json!({"word":word.trim().to_ascii_uppercase()})
            }
            (Progress::Cipher(cipher), Action::Hint) => {
                json!({"hint":true,"guesses":cipher.letters,"revealed":cipher.hints})
            }
            (Progress::Groups(groups), Action::Check) if groups.selected.len() == 4 => {
                let words = crate::boards::strings(&self.data["words"]);
                let selected = groups
                    .selected
                    .iter()
                    .map(|idx| words.get(*idx))
                    .collect::<Option<Vec<_>>>()?;
                let solved: Vec<_> = groups.solved.iter().map(|(name, _)| name).collect();
                json!({"words":selected,"solved":solved})
            }
            _ => return None,
        };
        request["guessJson"] = json!(guess.to_string());
        Some(request)
    }
    pub fn with_feedback(
        &mut self,
        feedback: Value,
        f: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.feedback = Some(feedback);
        let result = f(self);
        self.feedback = None;
        result
    }
    pub fn accept_finish(&mut self, response: Value) -> Result<(), String> {
        if self.draft.pending.is_none() {
            return Err("No daily finish is waiting.".into());
        }
        self.draft.pending = None;
        if response["valid"] != true {
            return Err(
                "The server did not accept this finish. Check the board and try again.".into(),
            );
        }
        self.draft.time_ms = completion_time(&response);
        self.draft.result = Some(ResultCard {
            won: response["status"] == "won",
            score: response["score"].as_u64().unwrap_or_default() as u32,
        });
        Ok(())
    }

    pub fn time_ms(&self) -> Option<u64> {
        self.draft.time_ms
    }

    pub fn record_practice_time(&mut self, millis: u64) {
        if !self.is_daily() && self.result().is_some() && self.draft.time_ms.is_none() {
            self.draft.time_ms = Some(millis.max(1));
        }
    }

    pub fn notes(&self, row: usize, col: usize) -> u16 {
        self.draft
            .notes
            .get(row)
            .and_then(|r| r.get(col))
            .copied()
            .unwrap_or_default()
    }

    pub fn edit_note(&mut self, row: usize, col: usize, digit: Option<u8>) {
        if self.pending().is_some()
            || self.result().is_some()
            || self.grid().get(row).and_then(|r| r.get(col)) != Some(&None)
        {
            return;
        }
        if self.draft.notes.is_empty() {
            self.draft.notes = self.givens.iter().map(|r| vec![0; r.len()]).collect();
        }
        if let Some(notes) = self.draft.notes.get_mut(row).and_then(|r| r.get_mut(col)) {
            match digit {
                Some(n @ 1..=9) => *notes ^= 1 << n,
                None => *notes = 0,
                _ => {}
            }
        }
    }

    pub fn result(&self) -> Option<&ResultCard> {
        self.draft.result.as_ref()
    }
    pub fn grid(&self) -> &[Vec<Option<u8>>] {
        &self.draft.grid
    }
    pub fn guesses(&self) -> &[Guess] {
        &self.draft.guesses
    }

    pub fn edit(&mut self, row: usize, col: usize, value: Option<u8>) {
        if self.pending().is_some()
            || self.result().is_some()
            || self.givens.get(row).and_then(|r| r.get(col)) != Some(&None)
        {
            return;
        }
        if self
            .draft
            .grid
            .get(row)
            .and_then(|r| r.get(col))
            .is_none_or(|old| *old == value)
        {
            return;
        }
        if self.draft.undo.len() == 100 {
            self.draft.undo.remove(0);
        }
        self.draft.undo.push(self.draft.grid.clone());
        self.draft.grid[row][col] = value;
    }

    pub fn undo(&mut self) {
        if self.result().is_none()
            && self.pending().is_none()
            && let Some(previous) = self.draft.undo.pop()
        {
            self.draft.grid = previous;
        }
    }

    /// Return a grid board to its givens as one Undo step. Other boards
    /// reset through their own `Action::Clear` reducer.
    pub fn reset(&mut self) {
        if self.result().is_some() || self.pending().is_some() || self.game.guess_field().is_some()
        {
            return;
        }
        if self.draft.grid != self.givens {
            self.draft.undo.push(self.draft.grid.clone());
            self.draft.grid = self.givens.clone();
        }
        self.draft.notes.clear();
    }

    /// Practice hint for grid boards: place one correct value in the first
    /// empty or wrong square. Dailies never hold a solution, so they get none.
    pub fn hint(&mut self) -> Option<(usize, usize)> {
        if self.is_daily() || self.result().is_some() || self.pending().is_some() {
            return None;
        }
        let want = |r: usize, c: usize| -> Option<u8> {
            match self.game {
                Game::Sudoku | Game::KillerSudoku | Game::Duo => {
                    let v = &self.solution["grid"][r][c];
                    v.as_u64().map(|n| n as u8).or(match v.as_str() {
                        Some("sun") => Some(1),
                        Some("moon") => Some(2),
                        _ => None,
                    })
                }
                Game::Crowns => crate::boards::items(&self.solution["queens"])
                    .iter()
                    .any(|q| q[0].as_u64() == Some(r as u64) && q[1].as_u64() == Some(c as u64))
                    .then_some(1),
                _ => None,
            }
        };
        let size = self.draft.grid.len();
        let mut target = None;
        // Wrong entries first, then the first square still to fill.
        for pass in 0..2 {
            for r in 0..size {
                for c in 0..self.draft.grid[r].len() {
                    if self.givens.get(r).and_then(|row| row.get(c)) != Some(&None) {
                        continue;
                    }
                    let (have, need) = (self.draft.grid[r][c], want(r, c));
                    let hit = if pass == 0 {
                        have.is_some() && have != need
                    } else {
                        have.is_none() && need.is_some()
                    };
                    if hit && target.is_none() {
                        target = Some((r, c, need));
                    }
                }
            }
        }
        let (r, c, value) = target?;
        self.edit(r, c, value);
        Some((r, c))
    }

    /// Practice hint for guess boards: the first position no guess has
    /// placed correctly yet, and its character. Dailies carry no solution.
    pub fn letter_hint(&self) -> Option<(usize, char)> {
        if self.is_daily() || self.result().is_some() {
            return None;
        }
        let answer = self.solution[self.game.guess_field()?]
            .as_str()?
            .to_ascii_uppercase();
        answer.chars().enumerate().find(|(i, _)| {
            !self
                .draft
                .guesses
                .iter()
                .any(|g| g.marks.get(*i) == Some(&Mark::Correct))
        })
    }

    pub fn guess(&mut self, input: &str) -> Result<(), String> {
        if self.result().is_some() || self.pending().is_some() {
            return Ok(());
        }
        let field = self.game.guess_field().ok_or("This puzzle uses a board.")?;
        let input = input.trim().to_ascii_uppercase();
        if self.game == Game::Arithmo
            && !puzzled_core::puzzle_play::arithmo::is_valid_equation(&input)
        {
            return Err("Enter a true equation with eight characters.".into());
        }
        let feedback = self.grade(&json!({ (field): input }))?;
        let marks: Vec<Mark> =
            serde_json::from_value(feedback["tiles"].clone()).map_err(|e| e.to_string())?;
        let won = marks.iter().all(|mark| *mark == Mark::Correct);
        self.draft.guesses.push(Guess { text: input, marks });
        let attempts = self.draft.guesses.len() as u32;
        if won || guess_limit(self.game.slug()).is_some_and(|limit| attempts >= limit) {
            let status = if won {
                SubmissionStatus::Won
            } else {
                SubmissionStatus::Lost
            };
            let guesses: Vec<_> = self.draft.guesses.iter().map(|guess| &guess.text).collect();
            if let Err(error) = self.finish(status, attempts, json!({"guesses": guesses})) {
                self.draft.guesses.pop();
                return Err(error);
            }
        }
        Ok(())
    }

    pub fn check(&mut self) -> Result<(), String> {
        if self.result().is_some() || self.pending().is_some() {
            return Ok(());
        }
        let grid = self.grid();
        let data = match self.game {
            Game::Sudoku | Game::KillerSudoku => json!({"finalGrid": grid}),
            Game::Crowns => {
                json!({"finalGrid": grid.iter().map(|r| r.iter().map(Option::is_some).collect::<Vec<_>>()).collect::<Vec<_>>()})
            }
            Game::Duo => {
                json!({"grid": grid.iter().map(|r| r.iter().map(|v| match v { Some(1) => Some("sun"), Some(2) => Some("moon"), _ => None }).collect::<Vec<_>>()).collect::<Vec<_>>()})
            }
            _ => return Err("Enter a guess first.".into()),
        };
        self.finish(SubmissionStatus::Won, 1, data)
    }

    pub fn grade(&self, guess: &Value) -> Result<Value, String> {
        if self.is_daily() {
            self.feedback
                .clone()
                .ok_or_else(|| "Connect to check your guess.".into())
        } else {
            grade_guess(self.game.slug(), &self.solution, guess)
        }
    }

    fn validate(&self, envelope: &SubmissionEnvelope) -> SubmissionVerdict {
        validate_submission(self.game.slug(), &self.puzzle, &self.solution, envelope)
    }

    pub fn progress(&self) -> &Progress {
        &self.draft.progress
    }

    pub fn apply(&mut self, action: crate::boards::Action) -> Result<(), String> {
        if self.result().is_some() || self.pending().is_some() {
            return Ok(());
        }
        let before = self.draft.progress.clone();
        let mut next = before.clone();
        let finish = next.apply(self, action)?;
        if let Some((status, attempts, data)) = finish {
            self.finish(status, attempts, data)?;
        }
        if next != before {
            if self.draft.moves.len() == 100 {
                self.draft.moves.remove(0);
            }
            self.draft.moves.push(before);
            self.draft.progress = next;
        }
        Ok(())
    }

    pub fn undo_extra(&mut self) {
        if self.result().is_none()
            && self.pending().is_none()
            && let Some(previous) = self.draft.moves.pop()
        {
            self.draft.progress = previous;
        }
    }

    fn finish(
        &mut self,
        status: SubmissionStatus,
        attempts: u32,
        data: Value,
    ) -> Result<(), String> {
        if let Some(mut request) = self.request() {
            request["submissionJson"] = json!(data.to_string());
            request["status"] = json!(if status == SubmissionStatus::Won {
                "won"
            } else {
                "lost"
            });
            request["attempts"] = json!(attempts);
            self.draft.pending = Some(request);
            return Ok(());
        }
        let SubmissionVerdict {
            valid: true,
            status: Some(status),
            score: Some(score),
            ..
        } = self.validate(&SubmissionEnvelope {
            status,
            attempts,
            time_spent_ms: 0,
            data,
        })
        else {
            return Err("Not quite. Check your entries and try again.".into());
        };
        self.draft.result = Some(ResultCard {
            won: status == SubmissionStatus::Won,
            score,
        });
        Ok(())
    }

    pub fn share_marks(&self) -> Vec<Vec<Mark>> {
        let Some(result) = self.result() else {
            return Vec::new();
        };
        if !self.draft.guesses.is_empty() {
            return self
                .draft
                .guesses
                .iter()
                .map(|guess| guess.marks.clone())
                .collect();
        }
        if let Progress::Quad(guesses) = self.progress() {
            return guesses
                .iter()
                .map(|(_, boards)| {
                    boards
                        .iter()
                        .map(|marks| {
                            if marks.iter().all(|m| *m == Mark::Correct) {
                                Mark::Correct
                            } else if marks.iter().any(|m| *m != Mark::Absent) {
                                Mark::Present
                            } else {
                                Mark::Absent
                            }
                        })
                        .collect()
                })
                .collect();
        }
        vec![vec![
            if result.won {
                Mark::Correct
            } else {
                Mark::Absent
            };
            3
        ]]
    }

    pub fn share_text(&self) -> Option<String> {
        let result = self.result()?;
        let pattern = self
            .share_marks()
            .iter()
            .map(|row| row.iter().map(|mark| mark.emoji()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n");
        let outcome = if result.won { "Solved" } else { "Not solved" };
        Some(format!(
            "Tryit • {} {}
{} · {}{}
{pattern}",
            self.game.title(),
            if self.is_daily() { "daily" } else { "practice" },
            self.day,
            outcome,
            self.time_ms().map_or_else(String::new, |ms| {
                let sec = ms / 1000;
                format!(" · {}:{:02}", sec / 60, sec % 60)
            })
        ))
    }
}

pub fn completion_time(value: &Value) -> Option<u64> {
    value["timeSpentMs"]
        .as_u64()
        .or_else(|| value["timeSpentMs"].as_str()?.parse().ok())
}

#[cfg(test)]
mod tests {
    mod journeys;
    use super::*;
    use puzzled_core::puzzle_play::generate::generate_seeded;

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 1).unwrap_or_else(|| panic!("test day"))
    }

    #[test]
    fn five_rejects_bad_input_then_grades_a_win_without_sharing_letters() -> Result<(), String> {
        let mut run = Run::new(day(), Game::Five)?;
        let seed = practice_internal_seed(Game::Five.slug(), i64::from(day().to_epoch_days()));
        let (_, solution) = generate_seeded(Game::Five.slug(), seed, None)?;
        let answer = solution["word"].as_str().ok_or("test word")?;
        assert!(run.guess("x").is_err());
        assert!(run.guesses().is_empty());
        assert!(run.share_text().is_none());
        run.guess(answer)?;
        assert_eq!(
            run.result(),
            Some(&ResultCard {
                won: true,
                score: 100
            })
        );
        let card = run.share_text().ok_or("missing card")?;
        assert!(card.contains("🟩🟩🟩🟩🟩"));
        assert!(
            !card
                .to_ascii_lowercase()
                .contains(&answer.to_ascii_lowercase())
        );
        run.guess(answer)?;
        assert_eq!(run.guesses().len(), 1);
        let mut journal = Journal::default();
        journal.save(&run);
        assert_eq!(journal.streak(day()), 1);
        assert_eq!(journal.played(day(), Game::Five), Some(true));
        Ok(())
    }

    #[test]
    fn persisted_grid_has_the_same_clues_and_preserves_undo_after_reopen()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut journal = Journal::default();
        let mut run = journal.open(day(), Game::Sudoku)?;
        let original = run.givens.clone();
        assert!(run.check().is_err());
        let editable = original
            .iter()
            .enumerate()
            .find_map(|(r, row)| row.iter().position(Option::is_none).map(|c| (r, c)))
            .ok_or("missing empty cell")?;
        let fixed = original
            .iter()
            .enumerate()
            .find_map(|(r, row)| row.iter().position(Option::is_some).map(|c| (r, c)))
            .ok_or("missing fixed cell")?;
        run.edit(fixed.0, fixed.1, None);
        assert_eq!(run.grid(), original);
        run.edit(editable.0, editable.1, Some(4));
        journal.save(&run);
        let restored: Journal = serde_json::from_slice(&serde_json::to_vec(&journal)?)?;
        let mut reopened = restored.open(day(), Game::Sudoku)?;
        assert_eq!(reopened.givens, original);
        assert_eq!(reopened.grid()[editable.0][editable.1], Some(4));
        reopened.undo();
        assert_eq!(reopened.grid(), original);
        assert_eq!(restored.streak(day()), 0);
        Ok(())
    }

    #[test]
    fn all_five_launch_under_the_same_offline_descriptor() -> Result<(), String> {
        let journal = Journal::default();
        for game in Game::ALL {
            let run = journal.open(day(), game)?;
            assert_eq!(run.game, game);
            assert_eq!(run.day, day());
            assert!(run.result().is_none());
            if game.guess_field().is_none() && game.uses_base_board() {
                assert!(!run.grid().is_empty());
                assert!(run.grid().iter().all(|row| row.len() == run.grid().len()));
            }
        }
        Ok(())
    }
}
