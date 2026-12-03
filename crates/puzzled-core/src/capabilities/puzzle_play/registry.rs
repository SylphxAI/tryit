//! The server catalogue: a slug owns its generator, grader and public projection.
use super::application::{
    grading, guess_grading,
    submission_validation::{
        logic, numbers, spatial, word_deduction, word_grid, wordplay, SubmissionEnvelope,
        SubmissionVerdict,
    },
};
use super::{domain::game_slugs::canonicalize_game_slug, generate};
use serde_json::{Map, Value};

type Generate = fn(i64, Option<&str>) -> Result<(Value, Value), String>;
type Validate = fn(&Value, &Value, &SubmissionEnvelope) -> SubmissionVerdict;
type Grade = fn(&Value, &Value) -> Result<Value, String>;
type Serve = fn(&mut Map<String, Value>, &Value);

pub(super) struct Game {
    pub slug: &'static str,
    pub difficulty: bool,
    pub generate: Generate,
    pub upgraded: Option<(&'static str, Generate)>,
    pub validate: Validate,
    pub guess: Option<(u32, Grade)>,
    pub solution: Option<fn(&Value) -> Value>,
    pub serve: Option<Serve>,
}

const GAMES: [Game; 19] = [
    Game {
        slug: "word-guess",
        difficulty: false,
        generate: generate::word_guess_v1,
        validate: word_deduction::word_guess,
        upgraded: None,
        guess: Some((6, guess_grading::grade_word_guess)),
        solution: None,
        serve: None,
    },
    Game {
        slug: "word-groups",
        difficulty: false,
        generate: generate::word_groups_v1,
        validate: wordplay::word_groups,
        upgraded: None,
        guess: Some((8, guess_grading::grade_word_groups)),
        solution: None,
        serve: None,
    },
    Game {
        slug: "word-hive",
        difficulty: false,
        generate: generate::word_hive::generate,
        validate: wordplay::word_hive,
        upgraded: None,
        guess: Some((1000, grading::word_hive::grade)),
        solution: Some(generate::word_hive::solution_submission),
        serve: Some(generate::serve_word_hive),
    },
    Game {
        slug: "crossword",
        difficulty: false,
        generate: generate::crossword_v1,
        validate: word_grid::crossword,
        upgraded: Some((generate::GENERATOR_CROSSWORD_V2, generate::crossword_v2)),
        guess: None,
        solution: Some(generate::crossword_submission),
        serve: Some(generate::hide_wrong_down_clues),
    },
    Game {
        slug: "sudoku",
        difficulty: true,
        generate: generate::sudoku_v1,
        validate: numbers::sudoku,
        upgraded: None,
        guess: None,
        solution: None,
        serve: None,
    },
    Game {
        slug: "nonogram",
        difficulty: true,
        generate: generate::nonogram::generate,
        validate: logic::nonogram,
        upgraded: Some((
            generate::GENERATOR_NONOGRAM_V2,
            generate::nonogram::generate_line_solvable,
        )),
        guess: None,
        solution: Some(generate::nonogram::solution_submission),
        serve: None,
    },
    Game {
        slug: "word-ladder",
        difficulty: false,
        generate: generate::word_ladder::generate,
        validate: wordplay::word_ladder,
        upgraded: None,
        guess: None,
        solution: Some(generate::word_ladder::solution_submission),
        serve: None,
    },
    Game {
        slug: "arithmo",
        difficulty: false,
        generate: generate::arithmo::generate,
        validate: numbers::arithmo,
        upgraded: None,
        guess: Some((6, grading::arithmo::grade)),
        solution: Some(generate::arithmo::solution_submission),
        serve: None,
    },
    Game {
        slug: "pattern-match",
        difficulty: false,
        generate: generate::pattern_match::generate,
        validate: logic::pattern_match,
        upgraded: None,
        guess: None,
        solution: Some(generate::pattern_match::solution_submission),
        serve: None,
    },
    Game {
        slug: "block-slide",
        difficulty: true,
        generate: generate::block_slide::generate,
        validate: spatial::block_slide,
        upgraded: None,
        guess: None,
        solution: Some(generate::block_slide::solution_submission),
        serve: None,
    },
    Game {
        slug: "crowns",
        difficulty: true,
        generate: generate::crowns_v1,
        validate: logic::queens,
        upgraded: None,
        guess: None,
        solution: None,
        serve: None,
    },
    Game {
        slug: "duo",
        difficulty: false,
        generate: generate::duo::generate,
        validate: logic::tango,
        upgraded: None,
        guess: None,
        solution: Some(generate::duo::solution_submission),
        serve: None,
    },
    Game {
        slug: "word-box",
        difficulty: false,
        generate: generate::word_box::generate,
        validate: wordplay::word_box,
        upgraded: None,
        guess: None,
        solution: Some(generate::word_box::solution_submission),
        serve: None,
    },
    Game {
        slug: "quad-words",
        difficulty: false,
        generate: generate::quad_words::generate,
        validate: word_deduction::quad_words,
        upgraded: None,
        guess: Some((9, grading::quad_words::grade)),
        solution: Some(generate::quad_words::solution_submission),
        serve: Some(generate::serve_quad_words),
    },
    Game {
        slug: "killer-sudoku",
        difficulty: true,
        generate: generate::killer_sudoku::generate,
        validate: numbers::killer_sudoku,
        upgraded: None,
        guess: None,
        solution: Some(generate::killer_sudoku::solution_submission),
        serve: None,
    },
    Game {
        slug: "cryptogram",
        difficulty: false,
        generate: generate::cryptogram::generate,
        validate: word_deduction::cryptogram,
        upgraded: None,
        guess: Some((30, grading::cryptogram::grade)),
        solution: Some(generate::cryptogram::solution_submission),
        serve: None,
    },
    Game {
        slug: "word-search",
        difficulty: false,
        generate: generate::word_search::generate,
        validate: word_grid::word_search,
        upgraded: None,
        guess: None,
        solution: Some(generate::word_search::solution_submission),
        serve: Some(generate::serve_word_search),
    },
    Game {
        slug: "number-path",
        difficulty: false,
        generate: generate::number_path::generate,
        validate: spatial::number_path,
        upgraded: None,
        guess: None,
        solution: Some(generate::number_path::solution_submission),
        serve: None,
    },
    Game {
        slug: "pip-place",
        difficulty: false,
        generate: generate::pip_place::generate,
        validate: spatial::pip_place,
        upgraded: None,
        guess: None,
        solution: Some(generate::pip_place::solution_submission),
        serve: None,
    },
];

pub(super) fn game(slug: &str) -> Option<&'static Game> {
    let slug = canonicalize_game_slug(slug);
    GAMES.iter().find(|game| game.slug == slug)
}

const fn slugs<const N: usize>(difficulty_only: bool) -> [&'static str; N] {
    let mut list = [""; N];
    let (mut cursor, mut out) = (0, 0);
    while cursor < GAMES.len() {
        if !difficulty_only || GAMES[cursor].difficulty {
            list[out] = GAMES[cursor].slug;
            out += 1;
        }
        cursor += 1;
    }
    assert!(out == N);
    list
}

pub(super) const SLUGS: [&str; GAMES.len()] = slugs(false);
pub(super) const DIFFICULTY_SLUGS: [&str; 5] = slugs(true);
