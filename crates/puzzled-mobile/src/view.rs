#![forbid(unsafe_code)]

use crate::practice::{Game, Journal, Mark, Run};
use chrono::{DateTime, Utc};
use keel::platform::{DeviceHaptics, HapticPreset, HapticsPort, HostFedServices, SharePayload};
use keel::prelude::*;
use keel::storage::{KvPort, open_default_kv};
use keel::ui::{TextAlign, environment, scroll};
use puzzled_core::puzzle_play::daily_time::product_day_key;
use std::{cell::RefCell, rc::Rc, time::SystemTime};

const JOURNAL: &str = "practice-v1";
const AMBER: Srgba = Srgba::rgb(0.957, 0.706, 0.165);
const INK: Srgba = Srgba::rgb(0.102, 0.090, 0.071);

struct Store {
    journal: Journal,
    kv: Option<Box<dyn KvPort>>,
    run: Option<Run>,
}

impl Store {
    fn open() -> Self {
        let kv = open_default_kv("tryit", "tryit").ok();
        let journal = kv
            .as_ref()
            .and_then(|kv| kv.get(JOURNAL).ok().flatten())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            journal,
            kv,
            run: None,
        }
    }

    fn write(&mut self) -> bool {
        let Some(run) = &self.run else {
            return true;
        };
        self.journal.save(run);
        self.kv.as_mut().is_some_and(|kv| {
            serde_json::to_vec(&self.journal).is_ok_and(|bytes| kv.set(JOURNAL, &bytes).is_ok())
        })
    }
}

type Model = Rc<RefCell<Store>>;

#[derive(Clone)]
enum Service {
    Share(String),
    Privacy,
    Terms,
}

fn install(build: &mut keel::WorldConfig<Service>) {
    build.input(
        |intents: Res<Intents<Service>>, mut host: ResMut<HostFedServices>| {
            use keel::platform::{LinksPort, SharePort};
            for intent in intents.iter() {
                match intent {
                    Service::Share(text) => {
                        let _ = host.share(SharePayload {
                            text: Some(text.clone()),
                            url: Some("https://tryit.fun".into()),
                            ..Default::default()
                        });
                    }
                    Service::Privacy => {
                        let _ = host.open_url("https://tryit.fun/privacy?embed=app");
                    }
                    Service::Terms => {
                        let _ = host.open_url("https://tryit.fun/terms?embed=app");
                    }
                }
            }
        },
    );
}

pub fn app() -> Component {
    runtime(
        |cx| World::create(cx, install),
        |world| {
            let model = Rc::new(RefCell::new(Store::open()));
            let page = signal(None::<Game>);
            let selected = signal(None::<(usize, usize)>);
            let revision = signal(0u64);
            let note = signal(String::new());
            let entry = signal(String::new());
            let env = environment();
            let style = env.map(|env| env.facets.accessibility.prefers_color_scheme == "dark");
            let screen =
                computed(move || (page.get(), revision.get(), style.get(), selected.get()));
            branch(screen, move |(page_now, _, dark, cursor)| {
                let day = product_day_key(DateTime::<Utc>::from(SystemTime::now()));
                let view = if let Some(game) = page_now {
                    let m = model.borrow();
                    match m.run.as_ref() {
                        Some(run) => {
                            let world = world.clone();
                            let share = if let Some(text) = run.share_text() {
                                secondary("Share result")
                                    .on_press(move |_| world.intent(Service::Share(text.clone())))
                            } else {
                                empty()
                            };
                            let controls = if run.result().is_some() {
                                let label = if run.result().is_some_and(|r| r.won) {
                                    "Nicely solved."
                                } else {
                                    "Practice complete."
                                };
                                col![heading(label), share].gap(SpaceRole::Sm)
                            } else if game.guess_field().is_some() {
                                let m = model.clone();
                                col![
                                    keel::ui::kit::text_field(
                                        "guess",
                                        entry,
                                        keel::ui::kit::TextFieldProps {
                                            label: "Your guess".into(),
                                            placeholder: if game == Game::Five {
                                                "Five letters".into()
                                            } else {
                                                "12+34=46".into()
                                            },
                                            ..Default::default()
                                        }
                                    ),
                                    primary("Guess").on_press(move |_| {
                                        let saved = change(&m, note, revision, |run| {
                                            run.guess(&entry.get())
                                        });
                                        if saved {
                                            entry.set(String::new());
                                        }
                                    })
                                ]
                                .gap(SpaceRole::Sm)
                            } else {
                                grid_controls(game, model.clone(), cursor, note, revision)
                            };
                            scroll(
                                "board-scroll",
                                0.,
                                vec![
                                    col![
                                        secondary("Practice room").on_press(move |_| {
                                            note.set(String::new());
                                            page.set(None);
                                        }),
                                        text("OFFLINE PRACTICE").text_size(12.).font_weight(700),
                                        heading(game.title()).text_size(39.).font_weight(800),
                                        text(game.rule()),
                                        board(run, cursor, selected, dark),
                                        controls,
                                        text(note).role(SemanticRole::Status),
                                    ]
                                    .gap(SpaceRole::Md)
                                    .pad(SpaceRole::Md),
                                ],
                            )
                        }
                        None => text("The board could not be opened."),
                    }
                } else {
                    let privacy = world.clone();
                    let terms = world.clone();
                    let mut games = Vec::new();
                    let state = model.borrow();
                    for game in Game::ALL {
                        let model = model.clone();
                        let label = match state.journal.played(day, game) {
                            Some(true) => format!("{}  ·  Solved", game.title()),
                            Some(false) => format!("{}  ·  Finished", game.title()),
                            None => game.title().to_string(),
                        };
                        games.push(secondary(label).on_press(move |_| {
                            let opened = { model.borrow().journal.open(day, game) };
                            match opened {
                                Ok(run) => {
                                    model.borrow_mut().run = Some(run);
                                    DeviceHaptics.preset(HapticPreset::ImpactLight);
                                    selected.set(None);
                                    note.set(String::new());
                                    entry.set(String::new());
                                    page.set(Some(game));
                                }
                                Err(_) => note
                                    .set("Could not load this board. Try another puzzle.".into()),
                            }
                        }));
                    }
                    let streak = state.journal.streak(day);
                    scroll("hub-scroll", 0., vec![col![
                    text(format!("TRYIT     /     {day}")).text_size(12.).font_weight(700),
                    heading("Practice room").text_size(40.).font_weight(800),
                    text("A little play goes a long way. These puzzles work offline, no sign-in needed."),
                    text(format!("{streak}-day practice streak")).font_weight(700),
                    column(games).gap(SpaceRole::Sm),
                    row![
                        secondary("Privacy policy").flex(1.).on_press(move |_| privacy.intent(Service::Privacy)),
                        secondary("Terms").flex(1.).on_press(move |_| terms.intent(Service::Terms)),
                    ].gap(SpaceRole::Sm),
                    text(note).role(SemanticRole::Status),
                ].gap(SpaceRole::Md).pad(SpaceRole::Md)])
                };
                let color = if dark {
                    Srgba::rgb(0.078, 0.075, 0.067)
                } else {
                    Srgba::rgb(0.988, 0.980, 0.961)
                };
                col![view.flex(1.).max_width(500.)]
                    .cross_axis(CrossAxisAlignment::Center)
                    .background(color)
                    .flex(1.)
            })
        },
    )
}

fn primary(label: &str) -> Component {
    button(label)
        .height(54.)
        .radius(12.)
        .background(AMBER)
        .modify_style(|s| s.foreground = Some(INK.into()))
}

fn secondary(label: impl Into<String>) -> Component {
    button(label.into()).height(48.).radius(12.)
}

fn change(
    model: &Model,
    note: Signal<String, Write>,
    revision: Signal<u64, Write>,
    f: impl FnOnce(&mut Run) -> std::result::Result<(), String>,
) -> bool {
    let mut model = model.borrow_mut();
    let Some(run) = model.run.as_mut() else {
        return false;
    };
    let had_result = run.result().is_some();
    match f(run) {
        Ok(()) => {
            if !had_result && run.result().is_some_and(|r| r.won) {
                DeviceHaptics.preset(HapticPreset::Success);
            }
            let saved = model.write();
            note.set(if saved {
                String::new()
            } else {
                "Progress is only saved for this session.".into()
            });
            revision.update(|n| *n += 1);
            true
        }
        Err(error) => {
            note.set(error);
            false
        }
    }
}

fn board(
    run: &Run,
    cursor: Option<(usize, usize)>,
    selected: Signal<Option<(usize, usize)>, Write>,
    dark: bool,
) -> Component {
    if run.game.guess_field().is_some() {
        let cols = if run.game == Game::Five { 5 } else { 8 };
        let rows = (0..6)
            .map(|row_idx| {
                let guess = run.guesses().get(row_idx);
                let letters: Vec<char> = guess
                    .map(|guess| guess.text.chars().collect())
                    .unwrap_or_default();
                let tiles = (0..cols)
                    .map(|col| {
                        let letter = letters.get(col).map(char::to_string).unwrap_or_default();
                        let mark = guess.and_then(|guess| guess.marks.get(col));
                        let (fill, ink) = match mark {
                            Some(Mark::Correct) => (Srgba::rgb(0.169, 0.702, 0.639), INK),
                            Some(Mark::Present) => (AMBER, INK),
                            Some(Mark::Absent) => (INK, Srgba::WHITE),
                            None if dark => (Srgba::rgb(0.22, 0.20, 0.18), Srgba::WHITE),
                            None => (Srgba::rgb(0.92, 0.90, 0.86), INK),
                        };
                        text(letter.clone())
                            .text_align(TextAlign::Center)
                            .font_weight(800)
                            .height(37.)
                            .width(35.)
                            .radius(7.)
                            .background(fill)
                            .modify_style(|s| s.foreground = Some(ink.into()))
                            .aria_label(
                                mark.map(|mark| format!("{letter}, {}", mark.label()))
                                    .unwrap_or_else(|| "Empty tile".into()),
                            )
                    })
                    .collect::<Vec<_>>();
                keel::ui::row(tiles).gap(SpaceRole::Xs)
            })
            .collect::<Vec<_>>();
        return column(rows).gap(SpaceRole::Xs);
    }
    let grid = run.grid();
    let size = grid.len();
    let palette = [
        Srgba::rgb(1.0, 0.54, 0.42),
        Srgba::rgb(0.17, 0.70, 0.64),
        Srgba::rgb(0.64, 0.59, 1.0),
        Srgba::rgb(0.52, 0.80, 0.43),
        Srgba::rgb(0.38, 0.72, 0.95),
        Srgba::rgb(0.96, 0.61, 0.75),
        Srgba::rgb(0.98, 0.80, 0.40),
        Srgba::rgb(0.89, 0.83, 0.70),
    ];
    let rows = grid
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            let cells = cells
                .iter()
                .enumerate()
                .map(|(c, value)| {
                    let glyph = match (run.game, value) {
                        (Game::Crowns, Some(_)) => "♛".into(),
                        (Game::Duo, Some(1)) => "☀".into(),
                        (Game::Duo, Some(2)) => "☾".into(),
                        (_, Some(n)) => n.to_string(),
                        (_, None) => String::new(),
                    };
                    let region = run.regions.get(r).and_then(|row| row.get(c)).copied();
                    let given = run
                        .givens
                        .get(r)
                        .and_then(|row| row.get(c))
                        .is_some_and(Option::is_some);
                    let highlighted = cursor == Some((r, c));
                    let (fill, ink) = if highlighted {
                        (AMBER, INK)
                    } else if let Some(region) = region {
                        (palette[usize::from(region) % palette.len()], INK)
                    } else if given {
                        if dark {
                            (Srgba::rgb(0.24, 0.22, 0.19), Srgba::WHITE)
                        } else {
                            (Srgba::rgb(0.91, 0.87, 0.80), INK)
                        }
                    } else if dark {
                        (Srgba::rgb(0.14, 0.13, 0.12), Srgba::WHITE)
                    } else {
                        (Srgba::WHITE, INK)
                    };
                    let label = format!(
                        "Row {}, column {}{}{}: {}",
                        r + 1,
                        c + 1,
                        region
                            .map(|n| format!(", region {}", n + 1))
                            .unwrap_or_default(),
                        if given { ", clue" } else { "" },
                        if glyph.is_empty() { "empty" } else { &glyph }
                    );
                    button(glyph)
                        .height(if size >= 9 { 36. } else { 46. })
                        .width(if size >= 9 { 34. } else { 45. })
                        .radius(5.)
                        .background(fill)
                        .modify_style(|s| s.foreground = Some(ink.into()))
                        .aria_label(label)
                        .on_press(move |_| {
                            DeviceHaptics.preset(HapticPreset::Selection);
                            selected.set(Some((r, c)));
                        })
                })
                .collect::<Vec<_>>();
            keel::ui::row(cells).modify_style(|s| s.gap = 2.)
        })
        .collect::<Vec<_>>();
    column(rows).modify_style(|s| s.gap = 2.)
}

fn grid_controls(
    game: Game,
    model: Model,
    cursor: Option<(usize, usize)>,
    note: Signal<String, Write>,
    revision: Signal<u64, Write>,
) -> Component {
    let keys: &[(&str, Option<u8>)] = match game {
        Game::Sudoku => &[
            ("1", Some(1)),
            ("2", Some(2)),
            ("3", Some(3)),
            ("4", Some(4)),
            ("5", Some(5)),
            ("6", Some(6)),
            ("7", Some(7)),
            ("8", Some(8)),
            ("9", Some(9)),
            ("Clear", None),
        ],
        Game::Duo => &[("Sun", Some(1)), ("Moon", Some(2)), ("Clear", None)],
        _ => &[("Crown", Some(1)), ("Clear", None)],
    };
    let keys = keys
        .chunks(5)
        .map(|chunk| {
            let buttons = chunk
                .iter()
                .map(|&(label, value)| {
                    let model = model.clone();
                    secondary(label).flex(1.).on_press(move |_| {
                        if let Some((r, c)) = cursor {
                            change(&model, note, revision, |run| {
                                run.edit(r, c, value);
                                Ok(())
                            });
                        } else {
                            note.set("Choose a square first.".into());
                        }
                    })
                })
                .collect::<Vec<_>>();
            keel::ui::row(buttons).gap(SpaceRole::Xs)
        })
        .collect::<Vec<_>>();
    let undo = model.clone();
    col![
        column(keys).gap(SpaceRole::Xs),
        row![
            secondary("Undo").on_press(move |_| {
                change(&undo, note, revision, |run| {
                    run.undo();
                    Ok(())
                });
            }),
            primary("Check board").on_press(move |_| {
                change(&model, note, revision, Run::check);
            }),
        ]
        .gap(SpaceRole::Sm)
    ]
    .gap(SpaceRole::Md)
}

#[cfg(test)]
mod tests {
    use super::*;
    use keel::app::{AppHostEvent, LaunchSpec, NativePaintHostSession, SemanticSource};
    use keel::ui::{SemanticAction, SemanticActionRequest, SemanticNode};

    fn paint(
        host: &mut NativePaintHostSession,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        host.tick(1.0 / 60.0);
        assert!(host.present_software()?.nonzero_pixels > 0);
        Ok(())
    }

    fn node(
        host: &NativePaintHostSession,
        label: &str,
    ) -> std::result::Result<SemanticNode, Box<dyn std::error::Error>> {
        host.semantic_snapshot()?
            .ok_or("missing native semantics")?
            .nodes
            .into_iter()
            .find(|node| node.label.as_deref() == Some(label))
            .ok_or_else(|| format!("missing {label}").into())
    }

    fn activate(
        host: &mut NativePaintHostSession,
        label: &str,
    ) -> std::result::Result<(), Box<dyn std::error::Error>> {
        let node = node(host, label)?;
        assert!(!node.is_clipped_out(), "{label} is outside the viewport");
        assert!(
            host.session_mut()
                .dispatch(AppHostEvent::Semantic {
                    source: SemanticSource::NativeSemantics,
                    request: SemanticActionRequest::new(node.id, SemanticAction::Activate),
                })
                .consumed
        );
        paint(host)
    }

    #[test]
    fn offline_guest_opens_a_playable_board_and_returns_to_the_hub()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let app = LaunchSpec::new("Tryit")
            .with_config(crate::config())
            .try_launch(app())?;
        let mut host = NativePaintHostSession::headless(app)?;
        paint(&mut host)?;
        for game in Game::ALL {
            let play = node(&host, game.title())?;
            assert!(play.bounds.width() <= 390.);
            assert!(play.bounds.height() >= 48.);
        }
        assert!(node(&host, "Sign in").is_err());
        activate(&mut host, "Five")?;
        assert!(node(&host, "Your guess").is_ok());
        assert!(node(&host, "Share result").is_err());
        activate(&mut host, "Practice room")?;
        assert!(node(&host, "Sudoku").is_ok());
        Ok(())
    }
}
