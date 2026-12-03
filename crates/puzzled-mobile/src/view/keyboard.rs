//! One native keyboard primitive: semantic keys, tactile feedback, and monotonic grading colors.
use super::{
    editorial::{Palette, hex},
    *,
};
use std::collections::BTreeMap;

pub(super) struct Layout {
    rows: [&'static str; 3],
    limit: usize,
}

impl Layout {
    pub fn for_game(game: Game) -> Self {
        let limit = match game {
            Game::Five | Game::QuadWords => 5,
            Game::Crossword | Game::Cryptogram => 1,
            _ => 32,
        };
        if game == Game::Arithmo {
            Self {
                rows: ["1234567890", "+-*/=", ""],
                limit: 8,
            }
        } else {
            Self {
                rows: ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"],
                limit,
            }
        }
    }
}

fn remember(keys: &mut BTreeMap<char, Mark>, word: &str, grades: &[Mark]) {
    fn priority(mark: Mark) -> u8 {
        match mark {
            Mark::Absent => 1,
            Mark::Present => 2,
            Mark::Correct => 3,
        }
    }
    for (letter, &mark) in word.chars().zip(grades) {
        let current = keys.entry(letter.to_ascii_uppercase()).or_insert(mark);
        if priority(mark) > priority(*current) {
            *current = mark;
        }
    }
}

pub(super) fn marks(run: &Run) -> BTreeMap<char, Mark> {
    let mut keys = BTreeMap::new();
    for guess in run.guesses() {
        remember(&mut keys, &guess.text, &guess.marks);
    }
    if let crate::boards::Progress::Quad(guesses) = run.progress() {
        for (word, grades) in guesses {
            for grade in grades {
                remember(&mut keys, word, grade);
            }
        }
    }
    keys
}

pub(super) fn entry(
    entry: Signal<String, Write>,
    model: &Model,
    p: Palette,
    layout: Layout,
    marks: BTreeMap<char, Mark>,
    show_entry: bool,
    commit: impl Fn(String) -> bool + 'static,
) -> Component {
    let commit = Rc::new(commit);
    let model = model.clone();
    let limit = layout.limit;
    let rows = layout
        .rows
        .into_iter()
        .filter(|row| !row.is_empty())
        .map(|row| {
            let row = row
                .chars()
                .map(|glyph| {
                    let (fill, ink, label) = match marks.get(&glyph) {
                        Some(Mark::Correct) => {
                            (hex(0x64CD9E), INK, format!("{glyph}, correct position"))
                        }
                        Some(Mark::Present) => (AMBER, INK, format!("{glyph}, wrong position")),
                        Some(Mark::Absent) => {
                            (hex(0x4C5260), Srgba::WHITE, format!("{glyph}, not present"))
                        }
                        None => (p.tray, p.ink, glyph.to_string()),
                    };
                    let model = model.clone();
                    let commit = commit.clone();
                    button(glyph.to_string())
                        .aria_label(label)
                        .height(46.)
                        .flex(1.)
                        .radius(7.)
                        .font_weight(800)
                        .text_size(16.)
                        .modify_style(|s| s.padding = Default::default())
                        .background(fill)
                        .color(ink)
                        .on_press(move |_| {
                            model.borrow().buzz(HapticPreset::ImpactLight);
                            if limit == 1 {
                                commit(glyph.to_string());
                            } else {
                                entry.update(|v| {
                                    if v.len() < limit {
                                        v.push(glyph);
                                    }
                                });
                            }
                        })
                })
                .collect::<Vec<_>>();
            keel::ui::row(row).modify_style(|s| s.gap = 4.)
        })
        .collect::<Vec<_>>();
    let erase = model.clone();
    let controls = if limit == 1 {
        empty()
    } else {
        row![
            p.control("⌫")
                .width(60.)
                .aria_label("Delete letter")
                .on_press(move |_| {
                    erase.borrow().buzz(HapticPreset::ImpactLight);
                    entry.update(|v| {
                        v.pop();
                    });
                }),
            primary("Enter ↵")
                .height(46.)
                .flex(1.)
                .aria_label("Enter")
                .on_press(move |_| {
                    let value = entry.get();
                    if !value.is_empty() && commit(value) {
                        entry.set(String::new());
                    }
                })
        ]
        .gap(SpaceRole::Xs)
    };
    col![
        if show_entry && limit > 1 {
            branch(entry, move |v| {
                text(if v.is_empty() { "·".into() } else { v })
                    .text_size(19.)
                    .font_weight(800)
                    .height(31.)
                    .aria_label("Current entry")
                    .text_align(TextAlign::Center)
            })
        } else {
            empty()
        },
        column(rows).modify_style(|s| s.gap = 4.),
        controls
    ]
    .modify_style(|s| s.gap = 4.)
}
