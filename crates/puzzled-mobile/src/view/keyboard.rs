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
                            (hex(0x2FB27A), INK, format!("{glyph}, correct position"))
                        }
                        Some(Mark::Present) => (AMBER, INK, format!("{glyph}, wrong position")),
                        Some(Mark::Absent) => (
                            if p.dark { hex(0x0B0A09) } else { hex(0xBDB5A8) },
                            if p.dark { hex(0x6F6A62) } else { hex(0x4A443B) },
                            format!("{glyph}, not present"),
                        ),
                        None => (p.card, p.ink, glyph.to_string()),
                    };
                    let model = model.clone();
                    let commit = commit.clone();
                    text(glyph.to_string())
                        .aria_label(label)
                        .role(SemanticRole::Button)
                        .height(50.)
                        .flex(1.)
                        .radius(9.)
                        .font_weight(700)
                        .text_size(19.)
                        .text_align(TextAlign::Center)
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
            row
        })
        .collect::<Vec<_>>();
    let erase = model.clone();
    let mut rows = rows;
    if limit > 1
        && let Some(last) = rows.last_mut()
    {
        let erase_key = col![super::icons::icon("key-erase", super::icons::Icon::Erase, 22., p.ink)]
            .flex(1.5)
            .height(50.)
            .radius(9.)
            .background(p.card)
            .main_axis(MainAxisAlignment::Center)
            .cross_axis(CrossAxisAlignment::Center)
            .role(SemanticRole::Button)
            .aria_label("Delete letter")
            .on_press(move |_| {
                erase.borrow().buzz(HapticPreset::ImpactLight);
                entry.update(|v| {
                    v.pop();
                });
            });
        let enter_key = p
            .action("Enter")
            .height(50.)
            .radius(9.)
            .text_size(14.)
            .flex(1.5)
            .modify_style(|s| s.padding = Default::default())
            .aria_label("Enter")
            .on_press(move |_| {
                let value = entry.get();
                if !value.is_empty() && commit(value) {
                    entry.set(String::new());
                }
            });
        last.insert(0, enter_key);
        last.push(erase_key);
    }
    let rows = rows
        .into_iter()
        .map(|row| keel::ui::row(row).modify_style(|s| s.gap = 5.))
        .collect::<Vec<_>>();
    let keys = col![
        if show_entry && limit > 1 {
            branch(entry, move |v| {
                text(if v.is_empty() { "·".into() } else { v })
                    .text_size(22.)
                    .font_weight(800)
                    .font_family("display")
                    .height(34.)
                    .aria_label("Current entry")
                    .text_align(TextAlign::Center)
            })
        } else {
            empty()
        },
        column(rows).modify_style(|s| s.gap = 7.),
    ]
    .modify_style(|s| s.gap = 7.);
    keys.pad(SpaceRole::Xs).radius(18.).background(p.tray)
}
