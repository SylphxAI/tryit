#![forbid(unsafe_code)]

mod extra;
mod shell;

use crate::native::{Daily, Intent, Native, Snapshot};
use shell::{Prefs, Screen, Theme};

use crate::practice::{Game, Journal, Mark, Run};
use chrono::{DateTime, Utc};
use keel::platform::{DeviceHaptics, HapticPreset, HapticsPort, HostFedServices, SharePayload};
use keel::prelude::*;
use keel::storage::{KvPort, open_default_kv};
use keel::ui::{TextAlign, environment, scroll};
use puzzled_core::puzzle_play::daily_time::product_day_key;
use std::{cell::RefCell, rc::Rc, time::SystemTime};

const PREFS: &str = "settings-v1";
const JOURNAL: &str = "practice-v1";
const AMBER: Srgba = Srgba::rgb(0.957, 0.706, 0.165);
const INK: Srgba = Srgba::rgb(0.102, 0.090, 0.071);

struct Store {
    journal: Journal,
    kv: Option<Box<dyn KvPort>>,
    run: Option<Run>,
    prefs: Prefs,
}

impl Store {
    fn open(persistent: bool) -> Self {
        let kv = persistent
            .then(|| open_default_kv("tryit", "tryit").ok())
            .flatten();
        let journal = kv
            .as_ref()
            .and_then(|kv| kv.get(JOURNAL).ok().flatten())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let prefs = kv
            .as_ref()
            .and_then(|kv| kv.get(PREFS).ok().flatten())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self {
            prefs,
            journal,
            kv,
            run: None,
        }
    }

    fn set_prefs(&mut self, prefs: Prefs) {
        self.prefs = prefs;
        if let Some(kv) = self.kv.as_mut()
            && let Ok(bytes) = serde_json::to_vec(&prefs)
        {
            let _ = kv.set(PREFS, &bytes);
        }
    }
    fn erase(&mut self) {
        self.run = None;
        self.journal = Journal::default();
        if let Some(kv) = self.kv.as_mut() {
            let _ = kv.remove(JOURNAL);
        }
    }
    fn buzz(&self, preset: HapticPreset) {
        if self.prefs.haptics {
            DeviceHaptics.preset(preset);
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
    Link(String),
    Native(Intent),
}

fn install(build: &mut keel::WorldConfig<Service>) {
    build.insert_resource(Native::new());
    build.input(
        |intents: Res<Intents<Service>>,
         mut host: ResMut<HostFedServices>,
         mut native: ResMut<Native>| {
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
                    Service::Link(url) => {
                        let _ = host.open_url(url);
                    }
                    Service::Native(intent) => native.intent(intent, &mut host),
                }
            }
        },
    );
    build.service(
        |mut native: ResMut<Native>, mut host: ResMut<HostFedServices>| native.tick(&mut host),
    );
}

pub fn app() -> Component {
    title_surface(true)
}

fn title_surface(persistent: bool) -> Component {
    runtime(
        |cx| World::create(cx, install),
        move |world| {
            let model = Rc::new(RefCell::new(Store::open(persistent)));
            let page = signal(None::<Game>);
            let home = signal(Screen::Home);
            let daily_day = signal(None::<chrono::NaiveDate>);
            let prefs = signal(model.borrow().prefs);
            let email = signal(String::new());
            let otp = signal(String::new());
            let snapshot = world.select(|world| {
                world
                    .resource::<Native>()
                    .map_or_else(Snapshot::default, |state| state.ui.clone())
            });
            let rank = Rank {
                world: world.clone(),
                model: model.clone(),
                pending: signal(false),
                serial: Rc::new(std::cell::Cell::new(0)),
                next: Rc::new(RefCell::new(None)),
            };
            let prefs_model = model.clone();
            keel::ui::effect(
                move || prefs.get(),
                move |new| prefs_model.borrow_mut().set_prefs(new),
            );
            keel::ui::effect(
                move || snapshot.get().reminder,
                move |reminder| {
                    if let Some(reminder) = reminder {
                        prefs.update(|p| p.reminders = reminder);
                    }
                },
            );
            let erase = model.clone();
            keel::ui::effect(
                move || snapshot.get().deleted,
                move |deleted| {
                    if deleted > 0 {
                        erase.borrow_mut().erase();
                        home.set(Screen::Settings);
                        page.set(None);
                        email.set(String::new());
                        otp.set(String::new());
                    }
                },
            );
            let selected = signal(None::<(usize, usize)>);
            let extra_cursor = signal(extra::Cursor::default());
            let revision = signal(0u64);
            let note = signal(String::new());
            let entry = signal(String::new());
            if prefs.get().reminders {
                world.intent(Service::Native(Intent::ResumeReminder));
            }
            let result_rank = rank.clone();
            keel::ui::effect(
                move || snapshot.get().daily,
                move |result| {
                    let Some((id, result)) = result else {
                        return;
                    };
                    let pending = {
                        let mut next = result_rank.next.borrow_mut();
                        if next.as_ref().is_none_or(|(current, _)| *current != id) {
                            return;
                        }
                        next.take().map(|(_, value)| value)
                    };
                    result_rank.pending.set(false);
                    match (pending,result) {
                    (Some(Reply::Catalog),Ok(value))=>{
                        let key=value["dayKey"].as_str().and_then(|v|chrono::NaiveDate::parse_from_str(v,"%Y-%m-%d").ok());
                        daily_day.set(key);
                        if key.is_none(){note.set("Daily puzzles are unavailable. Offline practice still works.".into());}
                    }
                    (Some(Reply::Open(day,game)),result)=>{
                        let opened=match result {
                            Ok(value)=>result_rank.model.borrow().journal.open_daily(day,game,value),
                            Err(crate::api::Error::Offline)=>result_rank.model.borrow().journal.cached(day,game).ok_or_else(||"No cached daily board. Try offline practice.".into()),
                            Err(_)=>Err("Daily play is unavailable. Try offline practice.".into()),
                        };
                        match opened {
                            Ok(run)=>{
                                let mut m=result_rank.model.borrow_mut();m.run=Some(run);m.write();m.buzz(HapticPreset::ImpactLight);drop(m);
                                selected.set(None);extra_cursor.set(extra::Cursor::default());entry.set(String::new());note.set(String::new());page.set(Some(game));
                            }
                            Err(error)=>note.set(error),
                        }
                    }
                    (Some(Reply::Grade(action)),Ok(feedback))=>{
                        let saved=change(&result_rank.model,note,revision,|run|run.with_feedback(feedback,|run|match action {Play::Guess(input)=>run.guess(&input),Play::Extra(action)=>run.apply(action)}));
                        if saved {entry.set(String::new());result_rank.finish_if_queued();}
                    }
                    (Some(Reply::Finish),Ok(value))=>{
                        // A definitive refusal clears the queued attempt, but keeps all moves.
                        let won=value["valid"]==true;
                        if won {change(&result_rank.model,note,revision,|run|run.accept_finish(value));}
                        else {
                            let mut m=result_rank.model.borrow_mut();
                            let error=m.run.as_mut().and_then(|run|run.accept_finish(value).err());
                            m.write();revision.update(|n|*n+=1);note.set(error.unwrap_or_default());
                        }
                    }
                    (Some(Reply::Finish),Err(_))=>note.set("Daily finish saved on this device. Reconnect and tap Retry sync.".into()),
                    (Some(Reply::Grade(_)),Err(_))=>note.set("Could not check the guess online. Your entry is still here.".into()),
                    (Some(Reply::Catalog),Err(_))=>note.set("Couldn't refresh today's list. Cached boards and offline practice still work.".into()),
                    _=>{},
                }
                },
            );
            let env = environment();
            let style = env.map(|env| env.facets.accessibility.prefers_color_scheme == "dark");
            let pending = rank.pending;
            let screen = computed(move || {
                (
                    page.get(),
                    revision.get(),
                    style.get(),
                    selected.get(),
                    extra_cursor.get(),
                    home.get(),
                    prefs.get(),
                    snapshot.get(),
                    daily_day.get(),
                    pending.get(),
                )
            });
            branch(
                screen,
                move |(
                    page_now,
                    _,
                    system_dark,
                    cursor,
                    _,
                    route,
                    prefs_now,
                    status,
                    daily_key,
                    pending,
                )| {
                    let locale = prefs_now.locale;
                    let dark = match prefs_now.theme {
                        Theme::System => system_dark,
                        Theme::Light => false,
                        Theme::Dark => true,
                    };
                    let day = product_day_key(DateTime::<Utc>::from(SystemTime::now()));
                    let view = if let Some(game) = page_now {
                        let m = model.borrow();
                        match m.run.as_ref() {
                            Some(run) => {
                                let world = world.clone();
                                let share = if let Some(text) = run.share_text() {
                                    secondary("Share result").on_press(move |_| {
                                        world.intent(Service::Share(text.clone()))
                                    })
                                } else {
                                    empty()
                                };
                                let controls = if pending {
                                    text(locale.t("Syncing…", "同步中…", "同步中…"))
                                } else if run.pending().is_some() {
                                    let retry = rank.clone();
                                    secondary(locale.t("Retry sync", "重試同步", "重试同步"))
                                        .on_press(move |_| retry.finish_if_queued())
                                } else if run.result().is_some() {
                                    let label = if run.result().is_some_and(|r| r.won) {
                                        "Nicely solved."
                                    } else {
                                        "Practice complete."
                                    };
                                    col![heading(label), share].gap(SpaceRole::Sm)
                                } else if game.guess_field().is_some() {
                                    let submit = rank.clone();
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
                                            if submit.play(Play::Guess(entry.get()), note, revision)
                                            {
                                                entry.set(String::new());
                                            }
                                        })
                                    ]
                                    .gap(SpaceRole::Sm)
                                } else if game.uses_base_board() {
                                    grid_controls(game, rank.clone(), cursor, note, revision)
                                } else {
                                    empty()
                                };
                                let puzzle = if game.uses_base_board() {
                                    board(run, cursor, selected, dark)
                                } else {
                                    extra::game(
                                        run,
                                        extra::Input {
                                            rank: rank.clone(),
                                            note,
                                            revision,
                                        },
                                        extra_cursor,
                                        entry,
                                        dark,
                                    )
                                };
                                let back = if run.is_daily() {
                                    locale.t("Daily puzzles", "每日謎題", "每日谜题")
                                } else {
                                    locale.t("Practice room", "練習室", "练习室")
                                };
                                let mode = if run.is_daily() {
                                    locale.t("DAILY PLAY", "每日挑戰", "每日挑战")
                                } else {
                                    locale.t("OFFLINE PRACTICE", "離線練習", "离线练习")
                                };
                                scroll(
                                    "board-scroll",
                                    0.,
                                    vec![
                                        col![
                                            secondary(back).on_press(move |_| {
                                                if pending {
                                                    return;
                                                }
                                                note.set(String::new());
                                                page.set(None);
                                            }),
                                            text(mode).text_size(12.).font_weight(700),
                                            heading(shell::game_copy(game, locale).0)
                                                .text_size(39.)
                                                .font_weight(800),
                                            text(shell::game_copy(game, locale).1),
                                            puzzle,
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
                        let state = model.borrow();
                        let mut body = Vec::new();
                        if route != Screen::Home {
                            body.push(
                                secondary(locale.t("Tryit home", "Tryit 首頁", "Tryit 首页"))
                                    .on_press(move |_| {
                                        if !pending {
                                            home.set(Screen::Home);
                                            note.set(String::new());
                                        }
                                    }),
                            );
                        }
                        match route {
                            Screen::Home => {
                                body.push(
                                    text(format!("TRYIT     /     {day}"))
                                        .text_size(12.)
                                        .font_weight(800),
                                );
                                body.push(
                                    heading(locale.t(
                                        "A little play goes a long way.",
                                        "每日玩一玩。",
                                        "每天玩一玩。",
                                    ))
                                    .text_size(40.)
                                    .font_weight(800),
                                );
                                body.push(text(locale.t("Nineteen quick brain games. Pick any three daily puzzles free.","19 款益智小遊戲，每日免費任選三款。","19 款益智小游戏，每天免费任选三款。")));
                                let refresh = rank.clone();
                                body.push(
                                    primary(locale.t("Daily puzzles", "每日謎題", "每日谜题"))
                                        .on_press(move |_| {
                                            home.set(Screen::Daily);
                                            note.set(String::new());
                                            refresh.send(Daily::Catalog, Reply::Catalog);
                                        }),
                                );
                                body.push(
                                    secondary(locale.t("Offline practice", "離線練習", "离线练习"))
                                        .on_press(move |_| home.set(Screen::Practice)),
                                );
                                body.push(
                                    secondary(locale.t("Settings", "設定", "设置"))
                                        .on_press(move |_| home.set(Screen::Settings)),
                                );
                            }
                            Screen::Practice | Screen::Daily => {
                                let practice = route == Screen::Practice;
                                body.push(
                                    heading(if practice {
                                        locale.t("Practice room", "練習室", "练习室")
                                    } else {
                                        locale.t("Daily puzzles", "每日謎題", "每日谜题")
                                    })
                                    .text_size(39.)
                                    .font_weight(800),
                                );
                                if practice {
                                    body.push(
                                        text(format!(
                                            "{} {}",
                                            state.journal.streak(day),
                                            locale.t(
                                                "day practice streak",
                                                "日練習連勝",
                                                "天练习连胜"
                                            )
                                        ))
                                        .font_weight(700),
                                    );
                                } else {
                                    if let Some(streak) = status.streak {
                                        body.push(text(format!(
                                            "{streak} {}",
                                            locale.t(
                                                "day daily streak",
                                                "日每日連勝",
                                                "天每日连胜"
                                            )
                                        )));
                                    }
                                    let refresh = rank.clone();
                                    body.push(
                                        secondary(locale.t(
                                            "Refresh daily list",
                                            "刷新每日清單",
                                            "刷新每日列表",
                                        ))
                                        .on_press(
                                            move |_| refresh.send(Daily::Catalog, Reply::Catalog),
                                        ),
                                    );
                                    let pay = world.clone();
                                    body.push(
                                        secondary(locale.t(
                                            "Tryit Plus",
                                            "Tryit Plus",
                                            "Tryit Plus",
                                        ))
                                        .on_press(
                                            move |_| {
                                                pay.intent(Service::Native(Intent::Products));
                                                home.set(Screen::Paywall);
                                            },
                                        ),
                                    );
                                }
                                let mut games = Vec::new();
                                for game in Game::ALL {
                                    let model = model.clone();
                                    let queued = rank.clone();
                                    let label = shell::game_copy(game, locale).0;
                                    let name = if practice
                                        && state.journal.played(day, game) == Some(true)
                                    {
                                        format!("{label} · ✓")
                                    } else {
                                        label.into()
                                    };
                                    games.push(secondary(name).on_press(move |_| {
                                    if pending {return;}
                                    if !practice {
                                        let key=daily_key.unwrap_or(day);
                                        let difficulty=if puzzled_core::puzzle_play::generate::DIFFICULTY_GAMES.contains(&game.slug()) {"easy"} else {""};
                                        if daily_key.is_none() {
                                            let cached=model.borrow().journal.cached(key,game);
                                            if let Some(run)=cached {model.borrow_mut().run=Some(run);selected.set(None);extra_cursor.set(extra::Cursor::default());entry.set(String::new());page.set(Some(game));}
                                            else {note.set("Refresh today's list before starting, or play offline practice.".into());}
                                        } else {queued.send(Daily::Open {game:game.slug().into(),difficulty:difficulty.into(),day:key.to_string()},Reply::Open(key,game));}
                                        return;
                                    }
                                    let opened={model.borrow().journal.open(day,game)};
                                    if let Ok(run)=opened {
                                        let mut m=model.borrow_mut();m.run=Some(run);m.buzz(HapticPreset::ImpactLight);
                                        selected.set(None);extra_cursor.set(extra::Cursor::default());note.set(String::new());entry.set(String::new());page.set(Some(game));
                                    } else {note.set("Could not load this board. Try another puzzle.".into());}
                                }));
                                }
                                body.push(column(games).gap(SpaceRole::Sm));
                            }
                            Screen::Settings => body.push(shell::settings(
                                home,
                                prefs,
                                prefs_now,
                                &status,
                                world.clone(),
                                email,
                                otp,
                            )),
                            Screen::Delete => {
                                body.push(shell::delete(home, locale, &status, world.clone()))
                            }
                            Screen::Paywall => {
                                body.push(shell::paywall(home, locale, &status, world.clone()))
                            }
                        }
                        if pending || status.busy {
                            body.push(text(locale.t("Working…", "處理中…", "处理中…")));
                        }
                        if !status.message.is_empty() {
                            body.push(text(status.message).role(SemanticRole::Status));
                        }
                        body.push(text(note).role(SemanticRole::Status));
                        scroll(
                            "hub-scroll",
                            0.,
                            vec![column(body).gap(SpaceRole::Md).pad(SpaceRole::Md)],
                        )
                    };
                    let color = if dark {
                        Srgba::rgb(0.078, 0.075, 0.067)
                    } else {
                        Srgba::rgb(0.988, 0.980, 0.961)
                    };
                    col![view.flex(1.).max_width(500.)]
                        .cross_axis(CrossAxisAlignment::Center)
                        .background(color)
                        .modify_style(move |s| {
                            s.foreground = Some(if dark {
                                Srgba::WHITE.into()
                            } else {
                                INK.into()
                            })
                        })
                        .flex(1.)
                },
            )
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
    let haptics = model.prefs.haptics;
    let Some(run) = model.run.as_mut() else {
        return false;
    };
    let had_result = run.result().is_some();
    match f(run) {
        Ok(()) => {
            if haptics && !had_result && run.result().is_some_and(|r| r.won) {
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
                    let mut glyph = match (run.game, value) {
                        (Game::Crowns, Some(_)) => "♛".into(),
                        (Game::Duo, Some(1)) => "☀".into(),
                        (Game::Duo, Some(2)) => "☾".into(),
                        (_, Some(n)) => n.to_string(),
                        (_, None) => String::new(),
                    };
                    let region = run.regions.get(r).and_then(|row| row.get(c)).copied();
                    if run.game == Game::KillerSudoku {
                        for cage in crate::boards::items(&run.data["cages"]) {
                            if cage["cells"][0] == serde_json::json!([r, c]) {
                                glyph = if glyph.is_empty() {
                                    format!("{}·", cage["sum"])
                                } else {
                                    format!("{}·{glyph}", cage["sum"])
                                };
                            }
                        }
                    }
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
                        .width(if size >= 9 { 29. } else { 45. })
                        .radius(5.)
                        .background(fill)
                        .modify_style(|s| s.foreground = Some(ink.into()))
                        .aria_label(label)
                        .on_press(move |_| {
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
    rank: Rank,
    cursor: Option<(usize, usize)>,
    note: Signal<String, Write>,
    revision: Signal<u64, Write>,
) -> Component {
    let model = rank.model.clone();
    let keys: &[(&str, Option<u8>)] = match game {
        Game::Sudoku | Game::KillerSudoku => &[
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
                if change(&model, note, revision, Run::check) {
                    rank.finish_if_queued();
                }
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
            .try_launch(title_surface(false))?;
        let mut host = NativePaintHostSession::headless(app)?;
        paint(&mut host)?;
        activate(&mut host, "Offline practice")?;
        for game in Game::ALL.into_iter().take(7) {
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

#[derive(Clone)]
enum Play {
    Guess(String),
    Extra(crate::boards::Action),
}
enum Reply {
    Catalog,
    Open(chrono::NaiveDate, Game),
    Grade(Play),
    Finish,
}
#[derive(Clone)]
struct Rank {
    world: shell::WorldUi,
    model: Model,
    pending: Signal<bool, Write>,
    serial: Rc<std::cell::Cell<u64>>,
    next: Rc<RefCell<Option<(u64, Reply)>>>,
}
impl Rank {
    fn send(&self, daily: Daily, reply: Reply) {
        if self.pending.get() {
            return;
        }
        let id = self.serial.get() + 1;
        self.serial.set(id);
        self.next.replace(Some((id, reply)));
        self.pending.set(true);
        self.world.intent(Service::Native(Intent::Daily(id, daily)));
    }
    fn play(
        &self,
        action: Play,
        note: Signal<String, Write>,
        revision: Signal<u64, Write>,
    ) -> bool {
        if self.pending.get() {
            return false;
        }
        let request = self
            .model
            .borrow()
            .run
            .as_ref()
            .and_then(|run| match &action {
                Play::Guess(guess) => run.ranked_guess(guess),
                Play::Extra(action) => run.rank_action(action),
            });
        if let Some(request) = request {
            self.send(Daily::Grade(request), Reply::Grade(action));
            return false;
        }
        let saved = change(&self.model, note, revision, |run| match action {
            Play::Guess(guess) => run.guess(&guess),
            Play::Extra(action) => run.apply(action),
        });
        if saved {
            self.finish_if_queued();
        }
        saved
    }
    fn finish_if_queued(&self) {
        let pending = self
            .model
            .borrow()
            .run
            .as_ref()
            .and_then(|run| run.pending().cloned());
        if let Some(payload) = pending {
            self.send(Daily::Finish(payload), Reply::Finish);
        }
    }
}
