//! The native widgets send discrete tap/keyboard intents to the same reducer
//! used by the headless tests. Every board keeps its own clue presentation.
use super::*;
use crate::boards::{
    Action, Cell, Direction, Grid, Progress, Spatial, blocks, cards, items, strings,
};
use serde_json::Value;

#[derive(Clone)]
pub(super) struct Input {
    pub locale: shell::Locale,
    pub rank: Rank,
    pub note: Signal<String, Write>,
    pub revision: Signal<u64, Write>,
}

impl Input {
    fn act(&self, action: Action) -> bool {
        self.rank
            .play(Play::Extra(action), self.note, self.revision)
    }
    fn control(&self, label: &str, action: Action) -> Component {
        let input = self.clone();
        secondary(label).on_press(move |_| {
            input.act(action.clone());
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Cursor {
    pub cell: Option<Cell>,
    pub dominos: Vec<Cell>,
    pub pips: [i32; 2],
    pub block: String,
    pub cipher: Option<String>,
}

pub(super) struct Surface {
    pub board: Component,
    pub controls: Component,
}

pub(super) fn game(
    run: &Run,
    input: Input,
    focus: Signal<Cursor, Write>,
    entry: Signal<String, Write>,
    dark: bool,
) -> Surface {
    let p = editorial::Palette::new(dark);
    let cursor = focus.get();
    let data = &run.data;
    let mut parts = Vec::new();
    let mut actions = Vec::new();
    let active = run.result().is_none() && run.pending().is_none() && !input.rank.pending.get();
    let mut check = Some("Check board");
    let mut clear = true;
    let mut undo = true;
    match run.progress() {
        Progress::Base => {
            return Surface {
                board: empty(),
                controls: empty(),
            };
        }
        Progress::Grid(Grid::Crossword(letters)) => {
            parts.push(matrix(letters.iter().map(Vec::len), 0., dark, |r, c| {
                let selected = cursor.cell == Some((r, c));
                let label = if letters[r][c].is_empty() {
                    "·"
                } else {
                    &letters[r][c]
                };
                Tile::new(label, selected).on(move || focus.update(|f| f.cell = Some((r, c))))
            }));
            let mut first = None;
            for (direction, key) in [("Across", "across"), ("Down", "down")] {
                for clue in items(&data["clues"][key]) {
                    let row = index(&clue["row"]);
                    let col = index(&clue["col"]);
                    first.get_or_insert((row, col));
                    let label = format!(
                        "{direction} {} · {}",
                        clue["number"],
                        clue["clue"].as_str().unwrap_or_default()
                    );
                    parts.push(
                        p.control(label)
                            .text_size(13.)
                            .on_press(move |_| focus.update(|f| f.cell = Some((row, col)))),
                    );
                }
            }
            let target = cursor.cell.or(first);
            let next_focus = focus;
            let lens: Vec<_> = letters.iter().map(Vec::len).collect();
            actions.push(entry_row(
                run,
                p,
                entry,
                input.clone(),
                move |word| Action::Entry(target, word),
                move || {
                    next_focus.update(|f| {
                        if let Some((r, c)) = target {
                            f.cell = if c + 1 < lens[r] {
                                Some((r, c + 1))
                            } else if r + 1 < lens.len() {
                                Some((r + 1, 0))
                            } else {
                                f.cell
                            };
                        }
                    })
                },
            ));
        }
        Progress::Grid(Grid::Nonogram(grid)) => {
            let header = items(&data["colClues"])
                .iter()
                .map(|clue| clues(clue, "\n"))
                .collect::<Vec<_>>();
            let width = grid.first().map_or(0, Vec::len);
            let size = cell_size(width, 70.);
            let mut rows = vec![
                keel::ui::row(
                    std::iter::once(text("").width(66.))
                        .chain(header.into_iter().map(|clue| {
                            text(clue)
                                .text_size(10.)
                                .text_align(TextAlign::Center)
                                .width(size)
                        }))
                        .collect::<Vec<_>>(),
                )
                .modify_style(|s| s.gap = 2.),
            ];
            for (r, row) in grid.iter().enumerate() {
                let lead = text(clues(&data["rowClues"][r], " "))
                    .text_size(10.)
                    .width(66.);
                let tiles = row.iter().enumerate().map(|(c, state)| {
                    let label = match state {
                        1 => "■",
                        2 => "×",
                        _ => "·",
                    };
                    let input = input.clone();
                    Tile::new(label, *state == 1)
                        .on(move || {
                            input.act(Action::Tap((r, c)));
                        })
                        .view(
                            size,
                            dark,
                            format!("Row {}, column {}: {label}", r + 1, c + 1),
                        )
                });
                rows.push(
                    keel::ui::row(std::iter::once(lead).chain(tiles).collect::<Vec<_>>())
                        .modify_style(|s| s.gap = 2.),
                );
            }
            parts.push(column(rows).modify_style(|s| s.gap = 2.));
        }
        Progress::Quad(guesses) => {
            clear = false;
            undo = false;
            check = None;
            let mut panels = Vec::new();
            for i in 0..4 {
                let mut lines = vec![text(format!("Board {}", i + 1)).font_weight(700)];
                for (word, grades) in guesses.iter().rev().take(9).rev() {
                    let marks = grades.get(i);
                    let cells = word
                        .chars()
                        .enumerate()
                        .map(|(col, ch)| {
                            let mark = marks.and_then(|m| m.get(col));
                            let color = match mark {
                                Some(Mark::Correct) => Srgba::rgb(0.17, 0.70, 0.64),
                                Some(Mark::Present) => AMBER,
                                _ => Srgba::rgb(0.41, 0.40, 0.38),
                            };
                            text(ch.to_string())
                                .aria_label(format!(
                                    "{ch}, {}",
                                    mark.map_or("no mark", |m| m.label())
                                ))
                                .width(28.)
                                .height(28.)
                                .text_align(TextAlign::Center)
                                .font_weight(800)
                                .radius(4.)
                                .background(color)
                        })
                        .collect::<Vec<_>>();
                    lines.push(keel::ui::row(cells).modify_style(|s| s.gap = 2.));
                }
                panels.push(column(lines).modify_style(|s| s.gap = 2.));
            }
            let mut panels = panels.into_iter();
            parts.push(
                keel::ui::row(panels.by_ref().take(2).collect::<Vec<_>>()).gap(SpaceRole::Md),
            );
            parts.push(keel::ui::row(panels.collect::<Vec<_>>()).gap(SpaceRole::Md));
            parts.push(text(format!("{} / 9 guesses", guesses.len())));
            actions.push(word_entry(run, p, entry, input.clone()));
        }
        Progress::Words(words) => {
            match run.game {
                Game::WordHive => {
                    let centre = data["centerLetter"].as_str().unwrap_or_default();
                    let mut keys = strings(&data["outerLetters"]);
                    keys.insert(keys.len() / 2, centre.to_string());
                    parts.extend(keys.chunks(4).map(|letters| {
                        keel::ui::row(
                            letters
                                .iter()
                                .map(|letter| {
                                    let token = letter.clone();
                                    let tile = if letter == centre {
                                        primary(letter)
                                    } else {
                                        secondary(letter)
                                    };
                                    tile.flex(1.).on_press(move |_| {
                                        entry.update(|v| {
                                            if v.len() < 32 {
                                                v.push_str(&token);
                                            }
                                        })
                                    })
                                })
                                .collect::<Vec<_>>(),
                        )
                        .gap(SpaceRole::Xs)
                    }));
                    parts.push(text(format!(
                        "{} / {} found",
                        words.len(),
                        data["totalWords"]
                    )));
                    check = Some("Finish with these words");
                }
                Game::WordBox => {
                    for side in ["top", "right", "bottom", "left"] {
                        let keys = strings(&data["box"][side]);
                        parts.push(
                            keel::ui::row(
                                std::iter::once(text(side).width(64.))
                                    .chain(keys.into_iter().map(|letter| {
                                        secondary(letter.clone()).flex(1.).on_press(move |_| {
                                            entry.update(|v| {
                                                if v.len() < 32 {
                                                    v.push_str(&letter);
                                                }
                                            })
                                        })
                                    }))
                                    .collect::<Vec<_>>(),
                            )
                            .gap(SpaceRole::Xs),
                        );
                    }
                }
                _ => parts.push(
                    text(format!(
                        "{} → {}",
                        data["startWord"]
                            .as_str()
                            .unwrap_or_default()
                            .to_uppercase(),
                        data["endWord"].as_str().unwrap_or_default().to_uppercase()
                    ))
                    .font_weight(800),
                ),
            }
            parts.push(text(words.join(if run.game == Game::WordHive {
                " · "
            } else {
                " → "
            })));
            actions.push(word_entry(run, p, entry, input.clone()));
        }
        Progress::Groups(groups) => {
            for (groups_band, (name, words)) in groups.solved.iter().enumerate() {
                parts.push(
                    col![
                        text(name.clone()).font_weight(800).color(INK),
                        text(words.join(" · ")).color(INK)
                    ]
                    .cross_axis(CrossAxisAlignment::Center)
                    .pad(SpaceRole::Sm)
                    .radius(12.)
                    .width(340.)
                    .background(editorial::hex(
                        [0xF4D35E, 0x8FD4A8, 0x9DB8F5, 0xC5A3EC][groups_band % 4],
                    )),
                );
            }
            let remaining: Vec<_> = strings(&data["words"])
                .into_iter()
                .enumerate()
                .filter(|(_, word)| {
                    !groups
                        .solved
                        .iter()
                        .any(|(_, members)| members.contains(word))
                })
                .collect();
            for chunk in remaining.chunks(4) {
                parts.push(
                    keel::ui::row(
                        chunk
                            .iter()
                            .map(|(i, word)| {
                                let selected = groups.selected.contains(i);
                                let (i, input) = (*i, input.clone());
                                let (fill, ink) = if selected {
                                    (p.ink, p.paper)
                                } else {
                                    (p.card, p.ink)
                                };
                                p.control(word)
                                    .background(fill)
                                    .color(ink)
                                    .height(64.)
                                    .radius(12.)
                                    .text_size(12.)
                                    .font_weight(800)
                                    .modify_style(|s| s.padding = Default::default())
                                    .flex(1.)
                                    .on_press(move |_| {
                                        input.act(Action::Tile(i));
                                    })
                            })
                            .collect::<Vec<_>>(),
                    )
                    .gap(SpaceRole::Xs),
                );
            }
            parts.push(text(format!(
                "{} mistakes left",
                4u32.saturating_sub(groups.mistakes)
            )));
            check = Some("Check group");
            undo = false;
        }
        Progress::Cipher(cipher) => {
            let encrypted = data["encryptedText"].as_str().unwrap_or_default();
            let plaintext: String = encrypted
                .chars()
                .map(|ch| {
                    if ch.is_ascii_uppercase() {
                        cipher
                            .letters
                            .get(&ch.to_string())
                            .and_then(|v| v.chars().next())
                            .unwrap_or('_')
                    } else {
                        ch
                    }
                })
                .collect();
            parts.push(text(plaintext).text_size(24.).font_weight(800));
            parts.push(text(encrypted.to_owned()));
            let unique: Vec<_> = encrypted
                .chars()
                .filter(char::is_ascii_uppercase)
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            for chunk in unique.chunks(5) {
                parts.push(
                    keel::ui::row(
                        chunk
                            .iter()
                            .map(|letter| {
                                let key = letter.to_string();
                                let got = cipher.letters.get(&key).map_or("·", String::as_str);
                                let label = format!("{key} → {got}");
                                let button = if cursor.cipher.as_ref() == Some(&key) {
                                    primary(&label)
                                } else {
                                    secondary(label)
                                };
                                button.text_size(11.).flex(1.).on_press(move |_| {
                                    focus.update(|c| c.cipher = Some(key.clone()))
                                })
                            })
                            .collect::<Vec<_>>(),
                    )
                    .gap(SpaceRole::Xs),
                );
            }
            let target = cursor
                .cipher
                .or_else(|| unique.first().map(char::to_string))
                .unwrap_or_default();
            actions.push(entry_row(
                run,
                p,
                entry,
                input.clone(),
                move |word| Action::Map(target.clone(), word),
                || {},
            ));
            actions.push(input.control("Reveal a letter", Action::Hint));
        }
        Progress::Spatial(board) => {
            return Surface {
                board: spatial(board, data, input, cursor, focus, dark, active),
                controls: empty(),
            };
        }
    }
    let fixed = !actions.is_empty();
    if active {
        let tools = board_actions(&input, run.game, dark, check, clear, undo);
        if fixed {
            actions.push(tools);
        } else {
            parts.push(tools);
        }
    }
    Surface {
        board: column(parts).gap(SpaceRole::Sm),
        controls: if active && fixed {
            column(actions).gap(SpaceRole::Xs)
        } else {
            empty()
        },
    }
}

fn index(v: &Value) -> usize {
    v.as_u64().unwrap_or_default() as usize
}
fn clues(v: &Value, sep: &str) -> String {
    let clues: Vec<_> = items(v).iter().map(Value::to_string).collect();
    if clues.is_empty() {
        "0".into()
    } else {
        clues.join(sep)
    }
}

fn board_actions(
    input: &Input,
    game: Game,
    dark: bool,
    check: Option<&str>,
    clear: bool,
    undo: bool,
) -> Component {
    let p = editorial::Palette::new(dark);
    let l = input.locale;
    let mut tools = Vec::new();
    if undo {
        let undo = input.clone();
        tools.push(tool(
            "tool-undo",
            icons::Icon::Undo,
            l.t("Undo", "復原", "撤销"),
            false,
            p,
            move || {
                change(&undo.rank.model, undo.note, undo.revision, |run| {
                    run.undo_extra();
                    Ok(())
                });
            },
        ));
    }
    let hint = input.clone();
    tools.push(tool(
        "tool-hint",
        icons::Icon::Hint,
        l.t("Hint", "提示", "提示"),
        false,
        p,
        move || {
            if game == Game::Cryptogram {
                hint.act(Action::Hint);
            } else {
                hint.note.set(shell::game_copy(game, l).1.into());
            }
        },
    ));
    if clear {
        let reset = input.clone();
        tools.push(tool(
            "tool-reset",
            icons::Icon::Reset,
            l.t("Reset", "重設", "重置"),
            false,
            p,
            move || {
                reset.act(Action::Clear);
            },
        ));
    }
    let mut out = vec![keel::ui::row(tools).gap(SpaceRole::Xs)];
    if let Some(label) = check {
        let input = input.clone();
        out.push(primary(label).on_press(move |_| {
            input.act(Action::Check);
        }));
    }
    column(out).gap(SpaceRole::Sm)
}

fn entry_row(
    run: &Run,
    p: editorial::Palette,
    entry: Signal<String, Write>,
    input: Input,
    action: impl Fn(String) -> Action + 'static,
    after: impl Fn() + 'static,
) -> Component {
    let model = input.rank.model.clone();
    keyboard::entry(
        entry,
        &model,
        p,
        keyboard::Layout::for_game(run.game),
        keyboard::marks(run),
        true,
        move |word| {
            if input.act(action(word)) {
                after();
                true
            } else {
                false
            }
        },
    )
}

fn word_entry(
    run: &Run,
    p: editorial::Palette,
    entry: Signal<String, Write>,
    input: Input,
) -> Component {
    entry_row(
        run,
        p,
        entry,
        input,
        |word| Action::Entry(None, word),
        || {},
    )
}

fn cell_size(cols: usize, left: f32) -> f32 {
    ((340. - left - 3. * cols.saturating_sub(1) as f32) / cols.max(1) as f32).clamp(14., 52.)
}

struct Tile {
    text: String,
    selected: bool,
    color: Option<Srgba>,
    tap: Option<Box<dyn Fn()>>,
}
impl Tile {
    fn new(text: impl Into<String>, selected: bool) -> Self {
        Self {
            text: text.into(),
            selected,
            color: None,
            tap: None,
        }
    }
    fn on(mut self, action: impl Fn() + 'static) -> Self {
        self.tap = Some(Box::new(action));
        self
    }
    fn tint(mut self, fill: Srgba) -> Self {
        self.color = Some(fill);
        self
    }
    fn view(self, size: f32, dark: bool, area: String) -> Component {
        let p = editorial::Palette::new(dark);
        let (fill, ink) = if self.selected {
            (AMBER, INK)
        } else if let Some(c) = self.color {
            (c, INK)
        } else {
            (p.card, p.ink)
        };
        let content = centered(
            text(self.text)
                .font_family("display")
                .font_weight(800)
                .text_size((size * 0.5).min(20.))
                .color(ink),
        );
        let content = if let Some(tap) = self.tap {
            content.role(SemanticRole::Button).on_press(move |_| tap())
        } else {
            content
        };
        content
            .aria_label(area)
            .width(size)
            .height(size)
            .text_size((size * 0.5).min(20.))
            .radius((size * 0.2).min(9.))
            .background(fill)
            .font_weight(800)
            .modify_style(move |s| {
                s.foreground = Some(ink.into());
                s.padding = Default::default();
            })
    }
}

fn matrix(
    widths: impl Iterator<Item = usize>,
    left: f32,
    dark: bool,
    tile: impl Fn(usize, usize) -> Tile,
) -> Component {
    let rows = widths
        .enumerate()
        .map(|(r, width)| {
            keel::ui::row(
                (0..width)
                    .map(|c| {
                        let tile = tile(r, c);
                        let area = format!("Row {}, column {}: {}", r + 1, c + 1, tile.text);
                        tile.view(cell_size(width, left), dark, area)
                    })
                    .collect::<Vec<_>>(),
            )
            .modify_style(|s| s.gap = 3.)
        })
        .collect::<Vec<_>>();
    let p = editorial::Palette::new(dark);
    column(rows)
        .modify_style(|s| s.gap = 3.)
        .pad(SpaceRole::Xs)
        .radius(16.)
        .background(p.tray)
}

fn slide_board(
    data: &Value,
    blocks: &[puzzled_core::puzzle_play::block_slide::Block],
    cursor: &Cursor,
    focus: Signal<Cursor, Write>,
    p: editorial::Palette,
    input: &Input,
) -> Component {
    use keel::ui::{Alignment, EdgeInsets, GestureEvent, GestureKind, stack};
    let (width, height) = (index(&data["gridWidth"]), index(&data["gridHeight"]));
    let (exit_x, exit_y) = (index(&data["exitX"]), index(&data["exitY"]));
    let target = blocks.iter().find(|block| block.is_target);
    let span_x = target.map_or(1., |block| block.width.max(1) as f32);
    let span_y = target.map_or(1., |block| block.height.max(1) as f32);
    let step = (298. / width.max(height).max(1) as f32).min(60.);
    let (w, h) = (width as f32 * step, height as f32 * step);
    let edge = |child: Component, x: f32, y: f32| {
        child
            .align(Alignment::TopStart)
            .inset(EdgeInsets::only(x, y, 0., 0.))
    };
    let mut layers = vec![
        empty()
            .width(w)
            .height(h)
            .radius(15.)
            .background(if p.dark {
                editorial::hex(0x252019)
            } else {
                editorial::hex(0xDDD1BE)
            }),
    ];
    for r in 0..height {
        for c in 0..width {
            let cell = col![empty()]
                .height(step - 5.)
                .width(step - 5.)
                .radius(7.)
                .cross_axis(CrossAxisAlignment::Center)
                .main_axis(MainAxisAlignment::Center)
                .background(p.tray);
            layers.push(edge(cell, c as f32 * step + 2.5, r as f32 * step + 2.5));
        }
    }
    // The target wins when its origin reaches the exit; its span determines
    // the opening at the wall (for example a 2-wide target needs a 2-wide gate).
    let (glyph, x, y, gate_w, gate_h) = if exit_y as f32 + span_y >= height as f32 {
        (
            "↓",
            exit_x as f32 * step + 3.,
            h - 9.,
            step * span_x - 6.,
            24.,
        )
    } else if exit_x as f32 + span_x >= width as f32 {
        (
            "→",
            w - 9.,
            exit_y as f32 * step + 3.,
            24.,
            step * span_y - 6.,
        )
    } else if exit_x == 0 {
        ("←", 0., exit_y as f32 * step + 3., 24., step * span_y - 6.)
    } else {
        ("↑", exit_x as f32 * step + 3., 0., step * span_x - 6., 24.)
    };
    let gate = col![text(glyph).text_size(18.).font_weight(800).color(INK)]
        .width(gate_w)
        .height(gate_h)
        .radius(6.)
        .background(AMBER)
        .main_axis(MainAxisAlignment::Center)
        .cross_axis(CrossAxisAlignment::Center)
        .aria_label("Exit gate");
    let extends_down = glyph == "↓";
    let extends_right = glyph == "→";
    let colors = [0xD9AA80, 0xD48B77, 0xE7BB65, 0xBD956E, 0xB49B89, 0xDDBFA4];
    let initial = items(&data["blocks"]);
    for (i, b) in blocks.iter().enumerate() {
        let id = b.id.clone();
        let slot = initial
            .iter()
            .position(|v| v["id"].as_str() == Some(id.as_str()))
            .unwrap_or(i);
        let selected = id == cursor.block || (cursor.block.is_empty() && b.is_target);
        let fill = if b.is_target {
            editorial::hex(0x65BB91)
        } else {
            editorial::hex(colors[slot % colors.len()])
        };
        let drag_id = id.clone();
        let drag_input = input.clone();
        let pan = std::cell::Cell::new(None::<Vec2>);
        let claimed = std::cell::Cell::new(false);
        let piece = col![if b.is_target {
            text("◆").font_weight(800).text_size(23.).color(INK)
        } else {
            empty()
        }]
        .width(b.width as f32 * step - 6.)
        .height(b.height as f32 * step - 6.)
        .cross_axis(CrossAxisAlignment::Center)
        .main_axis(MainAxisAlignment::Center)
        .radius(10.)
        .background(fill)
        .modify_style(|s| {
            s.border = Some(
                if selected {
                    INK
                } else {
                    editorial::hex(0x977150)
                }
                .into(),
            );
            s.border_width = if selected { 2. } else { 0.8 };
        })
        .role(SemanticRole::Button)
        .aria_label(if b.is_target {
            "Target block".into()
        } else {
            format!("Block {}", slot + 1)
        })
        .on_press(move |_| focus.update(|f| f.block = id.clone()))
        .on_gesture(&[GestureKind::Pan], move |input| match input.event {
            GestureEvent::DragStart { x, y } => {
                pan.set(Some(Vec2::new(x, y)));
                claimed.set(false);
            }
            GestureEvent::DragUpdate { x, y, .. } if !claimed.get() => {
                let Some(origin) = pan.get() else {
                    return;
                };
                let offset = Vec2::new(x, y) - origin;
                if offset.x.abs().max(offset.y.abs()) < step * 0.26 {
                    return;
                }
                claimed.set(true);
                let dir = if offset.x.abs() >= offset.y.abs() {
                    if offset.x < 0. {
                        Direction::Left
                    } else {
                        Direction::Right
                    }
                } else if offset.y < 0. {
                    Direction::Up
                } else {
                    Direction::Down
                };
                focus.update(|f| f.block = drag_id.clone());
                drag_input.act(Action::Move(drag_id.clone(), dir));
            }
            GestureEvent::DragEnd { .. } => {
                pan.set(None);
                claimed.set(false);
            }
            _ => {}
        });
        layers.push(edge(piece, b.x as f32 * step + 3., b.y as f32 * step + 3.));
    }
    layers.push(edge(gate, x, y));
    // Equal space on both sides preserves the centered board when the gate
    // protrudes horizontally.
    let well = stack(layers)
        .width(w)
        .height(h + if extends_down { 16. } else { 0. });
    col![if extends_right {
        well.margin(EdgeInsets::only(16., 0., 16., 0.))
    } else {
        well
    }]
    .cross_axis(CrossAxisAlignment::Center)
}

fn spatial(
    board: &Spatial,
    data: &Value,
    input: Input,
    cursor: Cursor,
    focus: Signal<Cursor, Write>,
    dark: bool,
    active: bool,
) -> Component {
    let mut parts = Vec::new();
    let check = match board {
        Spatial::Slide(moves) => {
            let board = blocks(data, moves);
            parts.push(slide_board(
                data,
                &board,
                &cursor,
                focus,
                editorial::Palette::new(dark),
                &input,
            ));
            parts.push(text(if moves.len() == 1 {
                "1 move".into()
            } else {
                format!("{} moves", moves.len())
            }));
            if active {
                parts.push(
                    keel::ui::row(
                        [
                            ("←", Direction::Left),
                            ("↑", Direction::Up),
                            ("↓", Direction::Down),
                            ("→", Direction::Right),
                        ]
                        .into_iter()
                        .map(|(label, dir)| {
                            let id = if cursor.block.is_empty() {
                                board
                                    .iter()
                                    .find(|block| block.is_target)
                                    .map(|block| block.id.clone())
                                    .unwrap_or_default()
                            } else {
                                cursor.block.clone()
                            };
                            input.control(label, Action::Move(id, dir)).flex(1.)
                        })
                        .collect::<Vec<_>>(),
                    )
                    .gap(SpaceRole::Xs),
                );
            }
            None
        }
        Spatial::Path(path) => {
            parts.push(matrix(
                items(&data["clues"]).iter().map(|row| items(row).len()),
                0.,
                dark,
                |r, c| {
                    let clue = data["clues"][r][c].as_u64().unwrap_or_default();
                    let visited = path.contains(&(r, c));
                    let input = input.clone();
                    Tile::new(
                        if clue > 0 {
                            clue.to_string()
                        } else if visited {
                            "●".into()
                        } else {
                            "·".into()
                        },
                        visited,
                    )
                    .on(move || {
                        input.act(Action::Tap((r, c)));
                    })
                },
            ));
            parts.push(text(format!(
                "{} / {} squares",
                path.len(),
                index(&data["size"]).pow(2)
            )));
            Some("Check path")
        }
        Spatial::Pips(tiles) => {
            let width = index(&data["cols"]);
            let height = index(&data["rows"]);
            let colors = [
                Srgba::rgb(0.68, 0.81, 0.94),
                Srgba::rgb(0.68, 0.87, 0.66),
                Srgba::rgb(0.95, 0.78, 0.66),
                Srgba::rgb(0.83, 0.76, 0.94),
                Srgba::rgb(0.95, 0.76, 0.87),
                Srgba::rgb(0.99, 0.89, 0.66),
            ];
            parts.push(matrix((0..height).map(|_| width), 0., dark, |r, c| {
                let pos = (r, c);
                let region = index(&data["regionOf"][r][c]);
                let placed = tiles.iter().find_map(|t| {
                    if t.a == pos {
                        Some(t.pa)
                    } else if t.b == pos {
                        Some(t.pb)
                    } else {
                        None
                    }
                });
                let label = placed.map_or_else(
                    || format!("{}", (b'A' + (region % 26) as u8) as char),
                    |p| p.to_string(),
                );
                Tile::new(label, cursor.dominos.contains(&pos))
                    .tint(colors[region % colors.len()])
                    .on(move || {
                        focus.update(|f| {
                            if placed.is_some() {
                                return;
                            }
                            if let Some(i) = f.dominos.iter().position(|v| *v == pos) {
                                f.dominos.remove(i);
                            } else {
                                if f.dominos.len() == 2 {
                                    f.dominos.clear();
                                }
                                f.dominos.push(pos);
                            }
                        })
                    })
            }));
            for region in items(&data["regions"]) {
                let id = (b'A' + (index(&region["id"]) % 26) as u8) as char;
                let rule = match region["kind"].as_str() {
                    Some("sum") => format!("Total {}", region["value"]),
                    Some("equal") => "Same pips".into(),
                    Some("unequal") => "Different pips".into(),
                    _ => "Any pips".into(),
                };
                parts.push(text(format!("{id} · {rule}")));
            }
            if active {
                let max = index(&data["maxPip"]) as i32;
                let pips = cursor.pips;
                let cells = cursor.dominos;
                let play = input.clone();
                parts.push(
                    row![
                        secondary(format!("First: {}", pips[0])).on_press(
                            move |_| focus.update(|f| f.pips[0] = (f.pips[0] + 1) % (max + 1))
                        ),
                        secondary(format!("Second: {}", pips[1])).on_press(
                            move |_| focus.update(|f| f.pips[1] = (f.pips[1] + 1) % (max + 1))
                        ),
                        secondary("Place").on_press(move |_| {
                            let &[a, b] = cells.as_slice() else {
                                play.note.set("Select two adjacent squares first.".into());
                                return;
                            };
                            if play.act(Action::Domino(a, b, pips[0], pips[1])) {
                                focus.update(|f| f.dominos.clear());
                            }
                        }),
                    ]
                    .gap(SpaceRole::Xs),
                );
            }
            Some("Check dominoes")
        }
        Spatial::Sets { selected, found } => {
            use puzzled_core::puzzle_play::pattern_match::{Color, Fill, Shape};
            let board = cards(data);
            for (row, chunk) in board.chunks(3).enumerate() {
                parts.push(
                    keel::ui::row(
                        chunk
                            .iter()
                            .enumerate()
                            .map(|(col, card)| {
                                let i = row * 3 + col;
                                let input = input.clone();
                                let glyph = match (card.shape, card.fill) {
                                    (Shape::Diamond, Fill::Solid) => "◆",
                                    (Shape::Diamond, _) => "◇",
                                    (Shape::Oval, Fill::Solid) => "●",
                                    (Shape::Oval, _) => "○",
                                    (Shape::Squiggle, _) => "∿",
                                };
                                let tint = match card.color {
                                    Color::Red => Srgba::rgb(0.97, 0.66, 0.61),
                                    Color::Green => Srgba::rgb(0.67, 0.88, 0.71),
                                    Color::Purple => Srgba::rgb(0.81, 0.72, 0.96),
                                };
                                let desc = format!("{:?}", card.fill);
                                let btn = if selected.contains(&card.id) {
                                    primary(&format!(
                                        "{} {desc}",
                                        glyph.repeat(card.count as usize)
                                    ))
                                } else {
                                    secondary(format!(
                                        "{} {desc}",
                                        glyph.repeat(card.count as usize)
                                    ))
                                    .background(tint)
                                    .modify_style(|s| s.foreground = Some(INK.into()))
                                };
                                btn.flex(1.)
                                    .text_size(12.)
                                    .aria_label(format!(
                                        "{:?}, {:?}, {:?}, {}",
                                        card.color, card.shape, card.fill, card.count
                                    ))
                                    .on_press(move |_| {
                                        input.act(Action::Tile(i));
                                    })
                            })
                            .collect::<Vec<_>>(),
                    )
                    .gap(SpaceRole::Xs),
                );
            }
            parts.push(text(format!(
                "{} / {} sets found",
                found.len(),
                data["totalSets"]
            )));
            Some("Check set")
        }
        Spatial::Search { first, found } => {
            let grid = items(&data["grid"]);
            parts.push(matrix(
                grid.iter().map(|r| items(r).len()),
                0.,
                dark,
                |r, c| {
                    let input = input.clone();
                    Tile::new(
                        grid[r][c].as_str().unwrap_or_default(),
                        *first == Some((r, c)),
                    )
                    .on(move || {
                        input.act(Action::Tap((r, c)));
                    })
                },
            ));
            parts.push(text(
                strings(&data["words"])
                    .iter()
                    .map(|word| {
                        if found.contains(word) {
                            format!("✓ {word}")
                        } else {
                            word.clone()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" · "),
            ));
            None
        }
    };
    if active {
        parts.push(board_actions(
            &input,
            input
                .rank
                .model
                .borrow()
                .run
                .as_ref()
                .map_or(Game::BlockSlide, |r| r.game),
            dark,
            check,
            true,
            true,
        ));
    }
    column(parts)
        .gap(SpaceRole::Sm)
        .cross_axis(CrossAxisAlignment::Center)
}
