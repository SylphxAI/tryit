use super::*;
use puzzled_core::puzzle_play::{word_box, word_ladder};

pub(super) fn quad(
    guesses: &mut Vec<(String, Vec<Vec<Mark>>)>,
    run: &Run,
    action: Action,
) -> Result<Finish, String> {
    let Action::Entry(_, word) = action else {
        return Err("Enter a five-letter word.".into());
    };
    let word = word.trim().to_ascii_uppercase();
    let feedback = run.grade(&json!({"word": word}))?;
    let boards: Vec<Vec<Mark>> =
        serde_json::from_value(feedback["boards"].clone()).map_err(|e| e.to_string())?;
    guesses.push((word, boards));
    let solved: Vec<bool> = (0..4)
        .map(|i| {
            guesses.iter().any(|(_, b)| {
                b.get(i)
                    .is_some_and(|tiles| tiles.iter().all(|mark| *mark == Mark::Correct))
            })
        })
        .collect();
    let won = solved.iter().all(|s| *s);
    if won || guesses.len() >= 9 {
        let history: Vec<_> = guesses.iter().map(|(word, _)| word).collect();
        Ok(Some((
            if won {
                SubmissionStatus::Won
            } else {
                SubmissionStatus::Lost
            },
            guesses.len() as u32,
            json!({"guessHistory": history, "solvedBoards": solved}),
        )))
    } else {
        Ok(None)
    }
}

impl Groups {
    pub(super) fn apply(&mut self, run: &Run, action: Action) -> Result<Finish, String> {
        let words = strings(&run.data["words"]);
        let selected = match action {
            Action::Tile(i) => {
                let word = words.get(i).ok_or("Choose a word from the board.")?;
                if self.solved.iter().any(|(_, ws)| ws.contains(word)) {
                    return Err("That group is already solved.".into());
                }
                toggle(&mut self.selected, i, 4)?;
                return Ok(None);
            }
            Action::Check if self.selected.len() == 4 => self
                .selected
                .iter()
                .map(|i| words.get(*i))
                .collect::<Option<Vec<_>>>()
                .ok_or("Choose four words.")?,
            _ => return Err("Choose four words that go together.".into()),
        };
        let names: Vec<_> = self.solved.iter().map(|(name, _)| name).collect();
        let graded = run.grade(&json!({"words": selected, "solved": names}))?;
        self.selected.clear();
        if graded["correct"] == true {
            self.solved.push((
                graded["category"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .into(),
                selected.into_iter().cloned().collect(),
            ));
        } else {
            self.mistakes += 1;
        }
        let won = self.solved.len() == 4;
        if won || self.mistakes == 4 {
            let groups: Vec<_> = self.solved.iter().map(|(_, words)| words).collect();
            Ok(Some((
                if won {
                    SubmissionStatus::Won
                } else {
                    SubmissionStatus::Lost
                },
                self.mistakes + self.solved.len() as u32,
                json!({"foundCategories":groups,"mistakes":self.mistakes}),
            )))
        } else {
            Ok(None)
        }
    }
}

impl Cipher {
    pub(super) fn apply(&mut self, run: &Run, action: Action) -> Result<Finish, String> {
        match action {
            Action::Map(key, value) => {
                let value = value.trim().to_ascii_uppercase();
                if !letter(&key)
                    || !run.data["encryptedText"]
                        .as_str()
                        .unwrap_or_default()
                        .contains(&key)
                    || self.hints.contains(&key)
                    || (!value.is_empty() && !letter(&value))
                {
                    return Err("Choose an unrevealed cipher letter and enter one letter.".into());
                }
                if value.is_empty() {
                    self.letters.remove(&key);
                } else {
                    self.letters.insert(key, value);
                }
                Ok(None)
            }
            Action::Hint
                if self.hints.len() < run.data["maxHints"].as_u64().unwrap_or(3) as usize =>
            {
                let feedback =
                    run.grade(&json!({"hint":true,"guesses":self.letters,"revealed":self.hints}))?;
                if let (Some(key), Some(value)) =
                    (feedback["encrypted"].as_str(), feedback["letter"].as_str())
                {
                    self.letters.insert(key.into(), value.into());
                    self.hints.push(key.into());
                }
                Ok(None)
            }
            Action::Hint => Err("No hints left.".into()),
            Action::Check => Ok(win(
                json!({"guesses":self.letters, "hintsUsed":self.hints.len()}),
            )),
            _ => Err("Choose a cipher letter.".into()),
        }
    }
}

pub(super) fn letter_box(data: &Value) -> Option<word_box::LetterBox> {
    let side = |key| -> Option<[char; 3]> {
        strings(&data["box"][key])
            .iter()
            .map(|s| s.chars().next())
            .collect::<Option<Vec<_>>>()?
            .try_into()
            .ok()
    };
    Some(word_box::LetterBox {
        top: side("top")?,
        right: side("right")?,
        bottom: side("bottom")?,
        left: side("left")?,
    })
}

pub(super) fn chain(words: &mut Vec<String>, run: &Run, action: Action) -> Result<Finish, String> {
    if let Action::Entry(_, word) = action {
        let word = word.trim().to_ascii_uppercase();
        if word.is_empty()
            || word.len() > 32
            || !word.bytes().all(|b| b.is_ascii_uppercase())
            || words.iter().any(|w| w.eq_ignore_ascii_case(&word))
        {
            return Err("Enter a new word using A–Z.".into());
        }
        match run.game {
            Game::WordLadder => {
                // Use the same dictionary as the shared generator, not a second list.
                const DICTIONARY: &str = include_str!(
                    "../../../puzzled-core/src/capabilities/puzzle_play/generate/data/word_ladder_words.txt"
                );
                let lower = word.to_ascii_lowercase();
                if !DICTIONARY.lines().any(|entry| entry == lower) {
                    return Err("That word is not in the ladder dictionary.".into());
                }
                if !words.last().is_some_and(|w| {
                    word_ladder::is_one_letter_change(&w.to_ascii_uppercase(), &word)
                }) {
                    return Err("Change exactly one letter.".into());
                }
            }
            Game::WordBox => {
                let board = letter_box(&run.data).ok_or("No letter box.")?;
                if word.len() < 3
                    || !word_box::uses_valid_letters(&board, &word)
                    || !word_box::has_valid_side_transitions(&board, &word)
                    || words
                        .last()
                        .is_some_and(|w| !word_box::starts_with_last_letter(w, &word))
                {
                    return Err(
                        "Use three or more letters, alternate sides and keep the chain connected."
                            .into(),
                    );
                }
            }
            Game::WordHive => {
                if run.grade(&json!({"word":word}))?["valid"] != true {
                    return Err("That word is not in this hive.".into());
                }
            }
            _ => return Err("Use the board controls.".into()),
        }
        words.push(word);
        Ok(None)
    } else if matches!(action, Action::Check) {
        Ok(win(match run.game {
            Game::WordLadder => json!({"path":words}),
            Game::WordBox => json!({"words":words}),
            Game::WordHive => json!({"foundWords":words}),
            _ => return Err("Use the board controls.".into()),
        }))
    } else {
        Err("Enter a word first.".into())
    }
}
