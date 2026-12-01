#![forbid(unsafe_code)]
//! Offline practice has a separate seed namespace, drafts, and results. Its
//! verdicts are local only: they cannot consume a free pick or award a daily finish.

use chrono::NaiveDate;
use puzzled_core::gamification::personal_streak::compute_personal_streak;
use puzzled_core::puzzle_play::application::{
    guess_grading::guess_limit,
    practice::{PracticeBoard, PracticePuzzle},
    submission_validation::{SubmissionEnvelope, SubmissionVerdict},
};
use puzzled_core::puzzle_play::scoring::SubmissionStatus;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Game {
    Five,
    Arithmo,
    Sudoku,
    Crowns,
    Duo,
}

impl Game {
    pub const ALL: [Self; 5] = [
        Self::Five,
        Self::Sudoku,
        Self::Crowns,
        Self::Duo,
        Self::Arithmo,
    ];

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Five => "word-guess",
            Self::Arithmo => "arithmo",
            Self::Sudoku => "sudoku",
            Self::Crowns => "crowns",
            Self::Duo => "duo",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Five => "Five",
            Self::Arithmo => "Arithmo",
            Self::Sudoku => "Sudoku",
            Self::Crowns => "Crowns",
            Self::Duo => "Duo",
        }
    }

    pub const fn rule(self) -> &'static str {
        match self {
            Self::Five => "Find the five-letter word. Each guess shows which letters are in place.",
            Self::Arithmo => {
                "Find the eight-character equation. Each guess shows which symbols are in place."
            }
            Self::Sudoku => "Use each number from 1 to 9 once per row, column, and 3×3 box.",
            Self::Crowns => "Place one crown in each row, column, and region. Crowns cannot touch.",
            Self::Duo => "Balance suns and moons in each row and column. No three alike in a row.",
        }
    }

    pub const fn guess_field(self) -> Option<&'static str> {
        match self {
            Self::Five => Some("word"),
            Self::Arithmo => Some("equation"),
            _ => None,
        }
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
}

impl Journal {
    pub fn streak(&self, day: NaiveDate) -> u32 {
        let days: Vec<_> = self.win_days.range(..=day).copied().collect();
        compute_personal_streak(day, &days, &[]).current_streak
    }

    fn key(day: NaiveDate, game: Game) -> String {
        format!("{day}/{}", game.slug())
    }

    pub fn played(&self, day: NaiveDate, game: Game) -> Option<bool> {
        self.drafts
            .get(&Self::key(day, game))?
            .result
            .as_ref()
            .map(|r| r.won)
    }

    pub fn open(&self, day: NaiveDate, game: Game) -> Result<Run, String> {
        let mut run = Run::new(day, game)?;
        if let Some(draft) = self.drafts.get(&Self::key(day, game)) {
            run.draft = draft.clone();
        }
        Ok(run)
    }

    pub fn save(&mut self, run: &Run) {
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

pub struct Run {
    pub game: Game,
    pub day: NaiveDate,
    board: PracticeBoard,
    pub givens: Vec<Vec<Option<u8>>>,
    pub regions: Vec<Vec<u8>>,
    draft: Draft,
}

impl Run {
    fn new(day: NaiveDate, game: Game) -> Result<Self, String> {
        let board =
            PracticePuzzle::new(game.slug(), i64::from(day.to_epoch_days()).max(1), "easy")?
                .generate()?;
        let data = board.client_data();
        let givens = match game {
            Game::Sudoku => {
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
        } else {
            Vec::new()
        };
        let draft = Draft {
            grid: givens.clone(),
            ..Default::default()
        };
        Ok(Self {
            game,
            day,
            board,
            givens,
            regions,
            draft,
        })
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
        if self.result().is_some() || self.givens.get(row).and_then(|r| r.get(col)) != Some(&None) {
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
            && let Some(previous) = self.draft.undo.pop()
        {
            self.draft.grid = previous;
        }
    }

    pub fn guess(&mut self, input: &str) -> Result<(), String> {
        if self.result().is_some() {
            return Ok(());
        }
        let field = self.game.guess_field().ok_or("This puzzle uses a board.")?;
        let input = input.trim().to_ascii_uppercase();
        if self.game == Game::Arithmo
            && !puzzled_core::puzzle_play::arithmo::is_valid_equation(&input)
        {
            return Err("Enter a true equation with eight characters.".into());
        }
        let feedback = self.board.grade(&json!({ (field): input }))?;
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
        if self.result().is_some() {
            return Ok(());
        }
        let grid = self.grid();
        let data = match self.game {
            Game::Sudoku => json!({"finalGrid": grid}),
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

    fn finish(
        &mut self,
        status: SubmissionStatus,
        attempts: u32,
        data: Value,
    ) -> Result<(), String> {
        let SubmissionVerdict {
            valid: true,
            status: Some(status),
            score: Some(score),
            ..
        } = self.board.validate(&SubmissionEnvelope {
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

    pub fn share_text(&self) -> Option<String> {
        let result = self.result()?;
        let pattern = self
            .draft
            .guesses
            .iter()
            .map(|guess| {
                guess
                    .marks
                    .iter()
                    .map(|mark| mark.emoji())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        let pattern = if pattern.is_empty() {
            "🟩🟩🟩"
        } else {
            &pattern
        };
        let outcome = if result.won { "Solved" } else { "Not solved" };
        Some(format!(
            "Tryit • {} practice
{} · {}
{pattern}",
            self.game.title(),
            self.day,
            outcome
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use puzzled_core::puzzle_play::application::practice::practice_internal_seed;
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
            if game.guess_field().is_none() {
                assert!(!run.grid().is_empty());
                assert!(run.grid().iter().all(|row| row.len() == run.grid().len()));
            }
        }
        Ok(())
    }
}
