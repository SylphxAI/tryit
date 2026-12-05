#![forbid(unsafe_code)]

mod catalog;
mod editorial;
mod extra;
mod icons;
mod keyboard;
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
const AMBER: Srgba = Srgba::rgb(242. / 255., 180. / 255., 44. / 255.);
const INK: Srgba = Srgba::rgb(23. / 255., 21. / 255., 18. / 255.);

struct Store {
    journal: Journal,
    kv: Option<Box<dyn KvPort>>,
    run: Option<Run>,
    prefs: Prefs,
    opened: std::time::Instant,
    saved: bool,
}

impl Store {
    fn open(kv: Option<Box<dyn KvPort>>, initial: Prefs) -> Self {
        let journal = kv
            .as_ref()
            .and_then(|kv| kv.get(JOURNAL).ok().flatten())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let prefs = kv
            .as_ref()
            .and_then(|kv| kv.get(PREFS).ok().flatten())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(initial);
        Self {
            prefs,
            journal,
            kv,
            run: None,
            opened: std::time::Instant::now(),
            saved: false,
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
    fn seen(&self) -> u32 {
        self.kv
            .as_ref()
            .and_then(|kv| kv.get("seen-hints").ok().flatten())
            .and_then(|v| v.try_into().ok())
            .map(u32::from_le_bytes)
            .unwrap_or_default()
    }
    fn set_seen(&mut self, bits: u32) {
        if let Some(kv) = self.kv.as_mut() {
            let _ = kv.set("seen-hints", &bits.to_le_bytes());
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
        self.saved = self.kv.as_mut().is_some_and(|kv| {
            serde_json::to_vec(&self.journal).is_ok_and(|bytes| kv.set(JOURNAL, &bytes).is_ok())
        });
        self.saved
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
    title_surface_with(
        || open_default_kv("tryit", "tryit").ok(),
        Prefs::default(),
        current_day,
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct BoardKey {
    day: chrono::NaiveDate,
    game: Game,
}

#[derive(Clone)]
struct BoardUi {
    page: Signal<Option<BoardKey>, Write>,
    note: Signal<String, Write>,
    entry: Signal<String, Write>,
    selected: Signal<Option<(usize, usize)>, Write>,
    extra: Signal<extra::Cursor, Write>,
    notes: Signal<bool, Write>,
    revision: Signal<u64, Write>,
    seen: Signal<u32, Write>,
    failure: Signal<Option<crate::api::Error>, Write>,
    offline: Signal<bool, Read>,
    connection_failed: Signal<bool, Write>,
    day: fn() -> chrono::NaiveDate,
    rank: Rank,
}

impl BoardUi {
    fn open(&self, key: BoardKey, practice: bool) {
        // A tap on a puzzle always opens it: an outstanding request from the
        // previous board is abandoned (its reply is dropped by serial), never
        // allowed to swallow the tap.
        self.rank.abandon();
        self.note.set(String::new());
        self.failure.set(None);
        self.connection_failed.set(false);
        self.entry.set(String::new());
        self.selected.set(None);
        self.extra.set(extra::Cursor::default());
        self.notes.set(false);
        self.rank.model.borrow_mut().run = None;
        self.page.set(Some(key));
        if practice {
            self.practice(key);
            return;
        }
        let cached = self.rank.model.borrow().journal.cached(key.day, key.game);
        if let Some(run) = cached {
            // An already started canonical board is safe to show immediately.
            self.show(run);
        } else if self.offline.get() {
            self.practice(key);
        } else {
            self.rank.open(key);
        }
    }

    fn show(&self, run: Run) {
        let mut model = self.rank.model.borrow_mut();
        model.run = Some(run);
        model.opened = std::time::Instant::now();
        model.write();
        model.buzz(HapticPreset::ImpactLight);
        self.revision.update(|n| *n += 1);
    }

    fn practice(&self, key: BoardKey) {
        self.note.set(String::new());
        self.failure.set(None);
        let local = self.rank.model.borrow().journal.open(key.day, key.game);
        match local {
            Ok(run) => self.show(run),
            Err(_) => self
                .note
                .set("This board couldn't open. Choose another puzzle.".into()),
        }
    }

    fn reply(
        &self,
        reply: Reply,
        result: std::result::Result<serde_json::Value, crate::api::Error>,
    ) {
        use crate::api::Error;
        match (reply, result) {
            (Reply::Open(key), result) if self.page.get() == Some(key) => match result {
                Ok(value) => {
                    let opened = self
                        .rank
                        .model
                        .borrow()
                        .journal
                        .open_daily(key.day, key.game, value);
                    match opened {
                        Ok(run) => self.show(run),
                        Err(error) => {
                            self.failure.set(Some(Error::Invalid));
                            self.note.set(error);
                        }
                    }
                }
                Err(error) => {
                    // Ranked play is an upgrade, never a gate: any failure to
                    // open the daily (offline, 5xx, refused, used-up free
                    // picks) plays today's local edition instead.
                    self.connection_failed.set(error == Error::Offline);
                    self.practice(key);
                    if matches!(error, Error::Rejected(402 | 403)) {
                        self.failure.set(Some(error));
                    }
                }
            },
            (Reply::Grade(action), Ok(feedback)) => {
                let saved = change(&self.rank.model, self.note, self.revision, |run| {
                    run.with_feedback(feedback, |run| match action {
                        Play::Guess(input) => run.guess(&input),
                        Play::Extra(action) => run.apply(action),
                    })
                });
                if saved {
                    self.entry.set(String::new());
                    self.rank.finish_if_queued();
                }
            }
            (Reply::Finish, Ok(value)) => {
                // A definitive refusal clears the queued attempt, not the board.
                let mut m = self.rank.model.borrow_mut();
                let accepted = m.run.as_mut().map(|run| run.accept_finish(value));
                m.write();
                if matches!(accepted, Some(Ok(()))) {
                    m.buzz(HapticPreset::Success);
                }
                self.revision.update(|n| *n += 1);
                self.note.set(
                    accepted
                        .and_then(std::result::Result::err)
                        .unwrap_or_default(),
                );
            }
            (Reply::Finish, Err(_)) => self
                .note
                .set("Finish saved here. Reconnect and tap Retry sync.".into()),
            (Reply::Grade(_), Err(_)) => self
                .note
                .set("Couldn't check that move online. Your entry is still here.".into()),
            _ => {}
        }
    }

    fn view(
        &self,
        key: BoardKey,
        pending: bool,
        l: shell::Locale,
        p: editorial::Palette,
        status: &Snapshot,
        tab: Signal<Screen, Write>,
    ) -> Component {
        let game = key.game;
        let back = self.clone();
        let m = self.rank.model.borrow();
        let label = shell::game_copy(game, l);
        let chip = |label: &str| {
            text(label.to_string())
                .text_size(12.)
                .font_weight(800)
                .color(p.muted)
                .pad(SpaceRole::Sm)
                .radius(14.)
                .background(p.tray)
        };
        let mode = if m.run.as_ref().is_some_and(|r| !r.is_daily()) {
            if self.offline.get() || self.connection_failed.get() {
                chip(l.t("Offline", "離線", "离线"))
            } else {
                chip(l.t("Practice", "練習", "练习"))
            }
        } else {
            empty().width(44.)
        };
        let back_button = col![icons::icon("board-back", icons::Icon::Back, 22., p.ink)]
            .width(44.)
            .height(44.)
            .radius(22.)
            .background(p.card)
            .main_axis(MainAxisAlignment::Center)
            .cross_axis(CrossAxisAlignment::Center)
            .role(SemanticRole::Button)
            .aria_label(l.t("Back to puzzles", "返回謎題", "返回谜题"))
            .on_press(move |_| {
                if back.rank.pending.get() && !back.rank.cancel_open() {
                    return;
                }
                back.page.set(None);
                back.note.set(String::new());
            });
        let header = row![
            back_button,
            col![
                editorial::display(label.0, 21.).color(p.ink),
                text(editorial::date_string(key.day, l))
                    .text_size(12.)
                    .font_weight(700)
                    .color(p.muted)
            ]
            .cross_axis(CrossAxisAlignment::Center)
            .flex(1.),
            mode,
        ]
        .gap(SpaceRole::Sm)
        .cross_axis(CrossAxisAlignment::Center);
        let inline = status_line(self.note, p);
        let Some(run) = m.run.as_ref() else {
            let body = col![
                editorial::preview(game),
                text(if pending {
                    l.t(
                        "Opening today's board…",
                        "正在開啟今日棋盤…",
                        "正在打开今日棋盘…",
                    )
                } else {
                    ""
                })
                .text_size(15.)
                .font_weight(700)
                .color(p.muted)
                .role(SemanticRole::Status),
                inline,
            ]
            .gap(SpaceRole::Lg)
            .cross_axis(CrossAxisAlignment::Center)
            .main_axis(MainAxisAlignment::Center)
            .flex(1.);
            return col![header, body]
                .gap(SpaceRole::Md)
                .pad(SpaceRole::Md)
                .flex(1.);
        };
        if let Some(result) = run.result() {
            let onward = self.clone();
            let share = self.rank.world.clone();
            let text_to_share = run.share_text().unwrap_or_default();
            let streak = if run.is_daily() {
                status.streak
            } else {
                Some(u64::from(m.journal.streak(key.day)))
            };
            let elapsed = run
                .time_ms()
                .or_else(|| status.completion(key.day, game).and_then(|(_, ms)| ms));
            let save_or_sync = if !m.saved {
                let again = self.clone();
                p.control(l.t(
                    "Retry saving to this device",
                    "重試儲存到此裝置",
                    "重试保存到此设备",
                ))
                .on_press(move |_| {
                    let saved = again.rank.model.borrow_mut().write();
                    again.note.set(if saved {
                        String::new()
                    } else {
                        l.t(
                            "Couldn't save to this device yet.",
                            "暫時未能儲存到此裝置。",
                            "暂时无法保存到此设备。",
                        )
                        .into()
                    });
                    again.revision.update(|v| *v += 1);
                })
            } else if !status.signed_in {
                let page = self.page;
                text(l.t(
                    "Saved on this device · Sign in to sync streak →",
                    "已儲存在此裝置 · 登入同步連勝 →",
                    "已保存到此设备 · 登录同步连胜 →",
                ))
                .text_size(13.)
                .font_weight(700)
                .color(p.accent_text)
                .text_align(TextAlign::Center)
                .pad(SpaceRole::Sm)
                .role(SemanticRole::Button)
                .on_press(move |_| {
                    page.set(None);
                    tab.set(Screen::Account);
                })
            } else {
                text(l.t("Saved on this device", "已儲存在此裝置", "已保存到此设备"))
                    .text_size(13.)
                    .color(p.muted)
            };
            let color = catalog::EDITIONS
                .iter()
                .find(|ed| ed.game == game)
                .map_or(0xF4B42A, |ed| ed.color);
            let fact = |value: String, caption: &str| {
                col![
                    text(value)
                        .font_family("display")
                        .font_weight(800)
                        .text_size(26.)
                        .tabular_numbers(true)
                        .color(INK),
                    text(caption.to_string())
                        .text_size(12.)
                        .font_weight(700)
                        .color(INK.with_alpha(0.7)),
                ]
                .cross_axis(CrossAxisAlignment::Center)
                .flex(1.)
            };
            return col![
                header,
                scroll(
                    "result-body",
                    0.,
                    vec![
                        col![
                            col![
                                text(if result.won {
                                    l.t("SOLVED", "完成", "完成")
                                } else {
                                    l.t("GAME OVER", "遊戲結束", "游戏结束")
                                })
                                .font_weight(800)
                                .text_size(12.)
                                .color(INK.with_alpha(0.72)),
                                editorial::display(
                                    if result.won {
                                        l.t("Nicely solved.", "解得漂亮。", "解得漂亮。")
                                    } else {
                                        l.t("Good try.", "下次再試。", "下次再试。")
                                    },
                                    38.
                                )
                                .color(INK),
                                editorial::result_tiles(run),
                                row![
                                    fact(
                                        elapsed.map_or_else(|| "–".into(), editorial::duration),
                                        l.t("Time", "時間", "时间")
                                    ),
                                    fact(
                                        streak.unwrap_or_default().to_string(),
                                        l.t("Streak", "連勝", "连胜")
                                    ),
                                ]
                                .pad(SpaceRole::Sm)
                                .radius(18.)
                                .background(Srgba::WHITE.with_alpha(0.45)),
                            ]
                            .gap(SpaceRole::Md)
                            .cross_axis(CrossAxisAlignment::Center)
                            .pad(SpaceRole::Lg)
                            .radius(28.)
                            .background(editorial::hex(color)),
                            p.action(l.t("Share result", "分享成果", "分享成果"))
                                .on_press(
                                    move |_| share.intent(Service::Share(text_to_share.clone()))
                                ),
                            p.control(l.t(
                                "Next daily puzzle →",
                                "下一個每日謎題 →",
                                "下一个每日谜题 →"
                            ))
                            .height(52.)
                            .radius(26.)
                            .on_press({
                                let today = (self.day)();
                                let next = next_game(today, game, &m.journal, status);
                                move |_| {
                                    tab.set(Screen::Today);
                                    onward.open(
                                        BoardKey {
                                            day: today,
                                            game: next,
                                        },
                                        false,
                                    );
                                }
                            }),
                            save_or_sync,
                            if run.is_daily() {
                                empty()
                            } else {
                                text(l.t(
                                    "Practice stays on this device.",
                                    "練習紀錄只留在這部裝置。",
                                    "练习记录只留在此设备。",
                                ))
                                .text_size(12.)
                                .color(p.muted)
                            },
                            inline,
                        ]
                        .gap(SpaceRole::Md)
                        .cross_axis(CrossAxisAlignment::Center)
                        .pad(SpaceRole::Md)
                    ]
                )
                .flex(1.),
            ]
            .gap(SpaceRole::Xs)
            .flex(1.);
        }
        let index = Game::ALL
            .iter()
            .position(|g| *g == game)
            .unwrap_or_default();
        let unseen = self.seen.get() & (1 << index) == 0;
        let hint_control = self.clone();
        let hint = if unseen {
            let dismiss = col![text("×").text_size(18.).font_weight(700).color(p.muted)]
                .width(32.)
                .height(32.)
                .main_axis(MainAxisAlignment::Center)
                .cross_axis(CrossAxisAlignment::Center)
                .role(SemanticRole::Button)
                .aria_label(l.t("Dismiss hint", "關閉提示", "关闭提示"))
                .on_press(move |_| hint_control.seen.update(|n| *n |= 1 << index));
            row![text(label.1).text_size(14.).color(p.ink).flex(1.), dismiss]
                .cross_axis(CrossAxisAlignment::Center)
                .gap(SpaceRole::Xs)
                .pad(SpaceRole::Sm)
                .radius(16.)
                .background(p.card)
        } else {
            empty()
        };
        let (puzzle, extra_controls) = if game.uses_base_board() {
            (
                board(
                    run,
                    self.selected.get(),
                    self.selected,
                    p,
                    &self.entry.get(),
                ),
                empty(),
            )
        } else {
            let surface = extra::game(
                run,
                extra::Input {
                    locale: l,
                    rank: self.rank.clone(),
                    note: self.note,
                    revision: self.revision,
                },
                self.extra,
                self.entry,
                p.dark,
            );
            (surface.board, surface.controls)
        };
        let bottom = if pending {
            text(l.t("Checking…", "檢查中…", "检查中…"))
                .color(p.muted)
                .role(SemanticRole::Status)
        } else if run.pending().is_some() {
            let r = self.rank.clone();
            primary(l.t("Retry sync", "重試同步", "重试同步"))
                .on_press(move |_| r.finish_if_queued())
        } else if game.guess_field().is_some() {
            let b = self.clone();
            col![
                guess_tools(self.clone(), p, l),
                keyboard::entry(
                    self.entry,
                    &self.rank.model,
                    p,
                    keyboard::Layout::for_game(game),
                    keyboard::marks(run),
                    false,
                    move |word| b.rank.play(Play::Guess(word), b.note, b.revision),
                )
            ]
            .gap(SpaceRole::Sm)
        } else if game.uses_base_board() {
            grid_controls(game, self.clone(), p, l)
        } else {
            extra_controls
        };
        col![
            header.pad(SpaceRole::Sm),
            scroll(
                "puzzle-body",
                0.,
                vec![
                    col![hint, puzzle]
                        .cross_axis(CrossAxisAlignment::Center)
                        .gap(SpaceRole::Md)
                        .pad(SpaceRole::Sm)
                ]
            )
            .flex(1.),
            col![inline, bottom]
                .gap(SpaceRole::Xs)
                .pad(SpaceRole::Sm)
                .background(p.paper),
        ]
        .gap(SpaceRole::Xs)
        .flex(1.)
    }
}

fn next_game(day: chrono::NaiveDate, game: Game, journal: &Journal, status: &Snapshot) -> Game {
    Game::ALL
        .into_iter()
        .cycle()
        .skip_while(|g| *g != game)
        .skip(1)
        .take(Game::ALL.len() - 1)
        .find(|&g| status.completion(day, g).is_none() && journal.completion(day, g).is_none())
        .unwrap_or(game)
}

fn current_day() -> chrono::NaiveDate {
    product_day_key(DateTime::<Utc>::from(SystemTime::now()))
}

fn status_line(note: Signal<String, Write>, p: editorial::Palette) -> Component {
    branch(note, move |value| {
        if value.is_empty() {
            empty()
        } else {
            text(value)
                .role(SemanticRole::Status)
                .text_size(13.)
                .font_weight(700)
                .pad(SpaceRole::Sm)
                .background(p.tray)
                .radius(10.)
                .color(p.ink)
        }
    })
}

fn title_surface_with(
    open_storage: impl Fn() -> Option<Box<dyn KvPort>> + 'static,
    initial: Prefs,
    day: fn() -> chrono::NaiveDate,
) -> Component {
    runtime(
        |cx| World::create(cx, install),
        move |world| {
            let model = Rc::new(RefCell::new(Store::open(open_storage(), initial)));
            let tab = signal(Screen::Today);
            let prefs = signal(model.borrow().prefs);
            let email = signal(String::new());
            let otp = signal(String::new());
            let archive_day = signal(None::<chrono::NaiveDate>);
            let plan = signal(String::from("tryit_plus_annual"));
            // Pushed screens stack above a tab root; Back pops to the previous one.
            let trail = Rc::new(RefCell::new(vec![Screen::Today]));
            {
                let trail = trail.clone();
                keel::ui::effect(
                    move || tab.get(),
                    move |screen| {
                        let mut trail = trail.borrow_mut();
                        if screen.is_root() {
                            trail.clear();
                        } else if let Some(i) = trail.iter().position(|s| *s == screen) {
                            trail.truncate(i);
                        }
                        trail.push(screen);
                    },
                );
            }
            let snapshot = world.select(|world| {
                world
                    .resource::<Native>()
                    .map_or_else(Snapshot::default, |state| state.ui.clone())
            });
            let env = environment();
            let offline = env.map(|env| env.facets.resources.network_offline);
            let b = BoardUi {
                page: signal(None),
                note: signal(String::new()),
                entry: signal(String::new()),
                selected: signal(None),
                extra: signal(extra::Cursor::default()),
                notes: signal(false),
                revision: signal(0),
                seen: signal(model.borrow().seen()),
                failure: signal(None),
                offline,
                connection_failed: signal(false),
                day,
                rank: Rank {
                    world: world.clone(),
                    model: model.clone(),
                    pending: signal(false),
                    serial: Rc::new(std::cell::Cell::new(0)),
                    next: Rc::new(RefCell::new(None)),
                },
            };
            let prefs_model = model.clone();
            keel::ui::effect(
                move || prefs.get(),
                move |new| prefs_model.borrow_mut().set_prefs(new),
            );
            let hints = model.clone();
            let seen = b.seen;
            keel::ui::effect(
                move || seen.get(),
                move |bits| hints.borrow_mut().set_seen(bits),
            );
            keel::ui::effect(
                move || snapshot.get().reminder,
                move |status| {
                    if let Some(reminder) = status {
                        prefs.update(|p| p.reminders = reminder);
                    }
                },
            );
            if prefs.get().reminders {
                world.intent(Service::Native(Intent::ResumeReminder));
            }
            let erase = model.clone();
            let page = b.page;
            keel::ui::effect(
                move || snapshot.get().deleted,
                move |deleted| {
                    if deleted > 0 {
                        erase.borrow_mut().erase();
                        tab.set(Screen::Stats);
                        page.set(None);
                        email.set(String::new());
                        otp.set(String::new());
                    }
                },
            );
            let board = b.clone();
            keel::ui::effect(
                move || snapshot.get().daily,
                move |reply| {
                    if let Some((id, result)) = reply
                        && let Some(reply) = board.rank.take(id)
                    {
                        board.reply(reply, result);
                    }
                },
            );
            let reconnect = b.clone();
            let was_offline = std::cell::Cell::new(offline.get());
            keel::ui::effect(
                move || offline.get(),
                move |offline| {
                    if was_offline.replace(offline) && !offline {
                        reconnect.connection_failed.set(false);
                        reconnect
                            .rank
                            .world
                            .intent(Service::Native(Intent::RefreshProgress));
                        if reconnect.page.get().is_some_and(|key| key.day == day()) {
                            reconnect.rank.finish_if_queued();
                        }
                    }
                },
            );
            let style = env.map(|env| env.facets.accessibility.prefers_color_scheme == "dark");
            let pending = b.rank.pending;
            let focus = b.extra;
            let redraw = computed({
                let b = b.clone();
                move || {
                    (
                        tab.get(),
                        b.page.get(),
                        prefs.get(),
                        style.get(),
                        snapshot.get(),
                        (archive_day.get(), plan.get()),
                        (
                            b.revision.get(),
                            b.selected.get(),
                            focus.get(),
                            pending.get(),
                            b.notes.get(),
                            b.seen.get(),
                            b.failure.get(),
                            b.entry.get(),
                            b.offline.get(),
                            b.connection_failed.get(),
                        ),
                    )
                }
            });
            branch(
                redraw,
                move |(
                    route,
                    page,
                    pref,
                    system_dark,
                    status,
                    (picked_day, _),
                    (_, _, _, pending, _, _, _, _, _, _),
                )| {
                    let l = pref.locale;
                    let p = editorial::Palette::new(match pref.theme {
                        Theme::Light => false,
                        Theme::Dark => true,
                        Theme::System => system_dark,
                    });
                    let today = day();
                    let view = if let Some(key) = page {
                        b.view(key, pending, l, p, &status, tab)
                    } else {
                        let open_online = b.clone();
                        let open_local = b.clone();
                        let state = model.borrow();
                        let mut bar = None;
                        let mut footer = None;
                        let (id, body) = match route {
                            Screen::Today => (
                                "today",
                                editorial::today(
                                    editorial::Today {
                                        journal: &state.journal,
                                        status: &status,
                                        day: today,
                                        open: Rc::new(move |game| {
                                            open_online.open(BoardKey { game, day: today }, false)
                                        }),
                                    },
                                    l,
                                    p,
                                ),
                            ),
                            Screen::Archive => {
                                let store = world.clone();
                                (
                                    "archive",
                                    editorial::archive(
                                        editorial::Archive {
                                            today,
                                            day: picked_day,
                                            selection: archive_day,
                                            journal: &state.journal,
                                            open: Rc::new(move |game| {
                                                if let Some(day) = picked_day {
                                                    open_local.open(BoardKey { game, day }, true);
                                                }
                                            }),
                                            plus: Rc::new(move || {
                                                store.intent(Service::Native(Intent::Products));
                                                tab.set(Screen::Paywall);
                                            }),
                                        },
                                        l,
                                        p,
                                    ),
                                )
                            }
                            Screen::Stats => (
                                "stats",
                                editorial::stats(
                                    &status,
                                    editorial::Summary {
                                        practice_streak: state.journal.streak(today),
                                        solved_today: editorial::solved_today(
                                            &state.journal,
                                            &status,
                                            today,
                                        ),
                                    },
                                    l,
                                    p,
                                    tab,
                                ),
                            ),
                            pushed => {
                                let trail = trail.clone();
                                let ctx = shell::Ctx {
                                    screen: tab,
                                    back: Rc::new(move || {
                                        let back = trail
                                            .borrow()
                                            .iter()
                                            .rev()
                                            .nth(1)
                                            .copied()
                                            .unwrap_or(Screen::Stats);
                                        tab.set(back);
                                    }),
                                    prefs,
                                    current: pref,
                                    snapshot: &status,
                                    world: world.clone(),
                                    email,
                                    otp,
                                    plan,
                                    p,
                                };
                                let (id, title, body) = match pushed {
                                    Screen::Settings => (
                                        "settings",
                                        l.t("Settings", "設定", "设置"),
                                        shell::settings(&ctx),
                                    ),
                                    Screen::Account => (
                                        "account",
                                        l.t("Account", "帳戶", "账户"),
                                        shell::account(&ctx),
                                    ),
                                    Screen::Delete => (
                                        "delete",
                                        l.t("Delete Account", "刪除帳戶", "删除账户"),
                                        shell::delete(&ctx),
                                    ),
                                    _ => {
                                        let (body, actions) = shell::paywall(&ctx);
                                        footer = Some(actions);
                                        ("plus", "Tryit Plus", body)
                                    }
                                };
                                bar = Some(shell::bar(title, l, p, ctx.back.clone()));
                                (id, body)
                            }
                        };
                        let message = if !route.is_root() || route == Screen::Stats {
                            if status.message.is_empty() {
                                empty()
                            } else {
                                text(status.message)
                                    .role(SemanticRole::Status)
                                    .text_size(13.)
                                    .pad(SpaceRole::Sm)
                                    .background(p.tray)
                                    .radius(10.)
                            }
                        } else {
                            empty()
                        };
                        col![
                            bar.unwrap_or_else(empty),
                            scroll(
                                id,
                                0.,
                                vec![
                                    col![
                                        message,
                                        body,
                                        if route == Screen::Today || route == Screen::Archive {
                                            empty()
                                        } else {
                                            empty().height(28.)
                                        }
                                    ]
                                    .gap(SpaceRole::Sm)
                                    .pad(SpaceRole::Md)
                                ]
                            )
                            .flex(1.),
                            footer.unwrap_or_else(empty),
                            // Focused flows (purchase, deletion) drop the tab bar.
                            if matches!(route, Screen::Paywall | Screen::Delete) {
                                empty()
                            } else {
                                editorial::tabs(route, tab, l, p)
                            }
                        ]
                        .flex(1.)
                    };
                    col![view.flex(1.).max_width(500.)]
                        .cross_axis(CrossAxisAlignment::Center)
                        .background(p.paper)
                        .themed(p.theme())
                        .flex(1.)
                },
            )
        },
    )
}

/// Center content on both axes inside a fixed-size control.
fn centered(content: Component) -> Component {
    col![content]
        .main_axis(MainAxisAlignment::Center)
        .cross_axis(CrossAxisAlignment::Center)
}

trait ColorComponent {
    fn color(self, color: Srgba) -> Self;
}
impl ColorComponent for Component {
    fn color(self, color: Srgba) -> Self {
        self.modify_style(|s| s.foreground = Some(color.into()))
    }
}

fn primary(label: &str) -> Component {
    button(label)
        .height(52.)
        .radius(26.)
        .font_weight(800)
        .text_size(16.)
        .background(AMBER)
        .modify_style(|s| s.foreground = Some(INK.into()))
}

fn secondary(label: impl Into<String>) -> Component {
    button(label.into())
        .kind(keel::ui::ButtonKind::Secondary)
        .height(48.)
        .radius(14.)
}

fn change(
    model: &Model,
    note: Signal<String, Write>,
    revision: Signal<u64, Write>,
    f: impl FnOnce(&mut Run) -> std::result::Result<(), String>,
) -> bool {
    let mut model = model.borrow_mut();
    let haptics = model.prefs.haptics;
    let elapsed = model.opened.elapsed().as_millis() as u64;
    let Some(run) = model.run.as_mut() else {
        return false;
    };
    let had_result = run.result().is_some();
    match f(run) {
        Ok(()) => {
            run.record_practice_time(elapsed);
            if haptics && !had_result && run.result().is_some_and(|r| r.won) {
                DeviceHaptics.preset(HapticPreset::Success);
            } else if haptics {
                DeviceHaptics.preset(HapticPreset::ImpactLight);
            }
            model.write();
            note.set(String::new());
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
    p: editorial::Palette,
    entry: &str,
) -> Component {
    let dark = p.dark;
    if run.game.guess_field().is_some() {
        let cols = if run.game == Game::Five { 5 } else { 8 };
        let (w, h, size) = if cols == 5 {
            (52., 52., 26.)
        } else {
            (39., 50., 22.)
        };
        let current = run.guesses().len();
        let rows = (0..6)
            .map(|row_idx| {
                let guess = run.guesses().get(row_idx);
                let letters: Vec<char> = guess
                    .map(|guess| guess.text.chars().collect())
                    .unwrap_or_else(|| {
                        if row_idx == current {
                            entry.chars().collect()
                        } else {
                            Vec::new()
                        }
                    });
                let tiles = (0..cols)
                    .map(|col| {
                        let letter = letters.get(col).map(char::to_string).unwrap_or_default();
                        let mark = guess.and_then(|guess| guess.marks.get(col));
                        let (fill, ink, border) = match mark {
                            Some(Mark::Correct) => (editorial::hex(0x2FB27A), INK, None),
                            Some(Mark::Present) => (AMBER, INK, None),
                            Some(Mark::Absent) if dark => {
                                (editorial::hex(0x3A3732), Srgba::WHITE, None)
                            }
                            Some(Mark::Absent) => (editorial::hex(0x5F584C), Srgba::WHITE, None),
                            None if !letter.is_empty() => (p.card, p.ink, Some((p.ink, 2.))),
                            None => (p.card, p.ink, Some((p.line, 2.))),
                        };
                        centered(
                            text(letter.clone())
                                .font_weight(800)
                                .text_size(size)
                                .font_family("display")
                                .color(ink),
                        )
                        .height(h)
                        .width(w)
                        .radius(10.)
                        .background(fill)
                        .modify_style(move |s| {
                            s.foreground = Some(ink.into());
                            if let Some((line, width)) = border {
                                s.border = Some(line.into());
                                s.border_width = width;
                            }
                        })
                        .aria_label(
                            mark.map(|mark| format!("{letter}, {}", mark.label()))
                                .unwrap_or_else(|| {
                                    if letter.is_empty() {
                                        "Empty tile".into()
                                    } else {
                                        letter
                                    }
                                }),
                        )
                    })
                    .collect::<Vec<_>>();
                keel::ui::row(tiles).modify_style(|s| s.gap = 6.)
            })
            .collect::<Vec<_>>();
        return column(rows).modify_style(|s| s.gap = 6.);
    }
    let grid = run.grid();
    let size = grid.len();
    let sudoku = matches!(run.game, Game::Sudoku | Game::KillerSudoku);
    let side = match size {
        9 => 37.,
        8 => 41.,
        7 => 46.,
        _ => 52.,
    };
    let regions_light = [
        0xFFD9CC, 0xC9EFE6, 0xDCD6FF, 0xD9F0C8, 0xCFE7FA, 0xFBD6E6, 0xFFEBB8, 0xEFE3CF, 0xE2F4F0,
    ];
    let regions_dark = [
        0x5A3328, 0x1F4A42, 0x3A3466, 0x324A26, 0x23425C, 0x55304A, 0x564616, 0x4A4031, 0x2C4A45,
    ];
    let entered = if dark {
        editorial::hex(0x7EA6FF)
    } else {
        editorial::hex(0x2458D6)
    };
    let cages = if run.game == Game::KillerSudoku {
        crate::boards::items(&run.data["cages"])
            .iter()
            .filter_map(|cage| {
                Some((
                    (
                        cage["cells"][0][0].as_u64()? as usize,
                        cage["cells"][0][1].as_u64()? as usize,
                    ),
                    cage["sum"].as_u64()?,
                ))
            })
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    let rows = grid
        .iter()
        .enumerate()
        .map(|(r, cells)| {
            let cells = cells
                .iter()
                .enumerate()
                .map(|(c, value)| {
                    let given = run
                        .givens
                        .get(r)
                        .and_then(|row| row.get(c))
                        .is_some_and(Option::is_some);
                    let glyph: String = match (run.game, value) {
                        (Game::Crowns, Some(_)) => "♛".into(),
                        (Game::Duo, Some(1)) => "☀".into(),
                        (Game::Duo, Some(2)) => "☾".into(),
                        (_, Some(n)) => n.to_string(),
                        (_, None) => String::new(),
                    };
                    let pencils = value.is_none().then(|| run.notes(r, c)).filter(|n| *n != 0);
                    let region = run.regions.get(r).and_then(|row| row.get(c)).copied();
                    let peer = cursor.is_some_and(|(sr, sc)| {
                        sudoku && (sr == r || sc == c || (sr / 3 == r / 3 && sc / 3 == c / 3))
                    });
                    let highlighted = cursor == Some((r, c));
                    let fill = if highlighted {
                        AMBER
                    } else if let Some(region) = region {
                        let set = if dark { &regions_dark } else { &regions_light };
                        let base = editorial::hex(set[usize::from(region) % set.len()]);
                        if peer { base.with_alpha(0.7) } else { base }
                    } else if peer {
                        p.tray
                    } else {
                        p.card
                    };
                    let ink = if highlighted {
                        INK
                    } else if run.game == Game::Duo && *value == Some(1) {
                        editorial::hex(if dark { 0xF7CF73 } else { 0xB86E00 })
                    } else if run.game == Game::Duo && *value == Some(2) {
                        editorial::hex(if dark { 0xB7C4FF } else { 0x3F51B5 })
                    } else if given || !sudoku {
                        p.ink
                    } else {
                        entered
                    };
                    let cage = cages
                        .iter()
                        .find(|(at, _)| *at == (r, c))
                        .map(|(_, sum)| *sum);
                    let label = format!(
                        "Row {}, column {}{}{}: {}",
                        r + 1,
                        c + 1,
                        region
                            .map(|n| format!(", region {}", n + 1))
                            .unwrap_or_default(),
                        if given { ", clue" } else { "" },
                        if let Some(sum) = cage {
                            if glyph.is_empty() {
                                format!("{sum}·")
                            } else {
                                format!("{sum}·{glyph}")
                            }
                        } else if glyph.is_empty() {
                            "empty".into()
                        } else {
                            glyph.clone()
                        }
                    );
                    let main = if let Some(bits) = pencils {
                        text(
                            (1..=9)
                                .filter(|n| bits & (1 << n) != 0)
                                .map(|n| n.to_string())
                                .collect::<String>(),
                        )
                        .text_size(9.)
                        .font_weight(700)
                        .color(p.muted)
                    } else {
                        text(glyph)
                            .text_size(if run.game == Game::Crowns {
                                side * 0.5
                            } else {
                                side * 0.52
                            })
                            .font_weight(if given { 800 } else { 700 })
                            .color(ink)
                    };
                    let face = if let Some(sum) = cage {
                        use keel::ui::{Alignment, EdgeInsets, stack};
                        stack([
                            text(sum.to_string())
                                .text_size(9.)
                                .font_weight(800)
                                .color(p.ink)
                                .align(Alignment::TopStart)
                                .inset(EdgeInsets::only(3., 1., 0., 0.)),
                            main.align(Alignment::Center),
                        ])
                        .width(side)
                        .height(side)
                    } else {
                        main
                    };
                    col![face]
                        .cross_axis(CrossAxisAlignment::Center)
                        .main_axis(MainAxisAlignment::Center)
                        .role(SemanticRole::Button)
                        .height(side)
                        .width(side)
                        .radius(if sudoku { 0. } else { 8. })
                        .background(fill)
                        .modify_style(|s| s.padding = Default::default())
                        .aria_label(label)
                        .on_press(move |_| {
                            selected.set(Some((r, c)));
                        })
                })
                .collect::<Vec<_>>();
            let mut cells = cells.into_iter();
            if sudoku {
                let boxes = (0..3)
                    .map(|_| {
                        keel::ui::row(cells.by_ref().take(3).collect::<Vec<_>>())
                            .modify_style(|s| s.gap = 1.)
                    })
                    .collect::<Vec<_>>();
                keel::ui::row(boxes).modify_style(|s| s.gap = 3.)
            } else {
                keel::ui::row(cells.collect::<Vec<_>>()).modify_style(|s| s.gap = 4.)
            }
        })
        .collect::<Vec<_>>();
    if sudoku {
        let mut rows = rows.into_iter();
        let bands = (0..3)
            .map(|_| column(rows.by_ref().take(3).collect::<Vec<_>>()).modify_style(|s| s.gap = 1.))
            .collect::<Vec<_>>();
        column(bands)
            .modify_style(|s| s.gap = 3.)
            .pad(SpaceRole::Xs)
            .radius(14.)
            .background(if dark {
                editorial::hex(0x5A564E)
            } else {
                editorial::hex(0x3A352D)
            })
            .clip(true)
    } else {
        column(rows)
            .modify_style(|s| s.gap = 4.)
            .pad(SpaceRole::Sm)
            .radius(18.)
            .background(p.card)
    }
}

/// A labelled tool: line icon over a short word, one 52pt press target.
fn tool(
    id: &str,
    glyph: icons::Icon,
    label: &str,
    active: bool,
    p: editorial::Palette,
    press: impl Fn() + 'static,
) -> Component {
    let ink = if active { p.paper } else { p.ink };
    col![
        icons::icon(id, glyph, 21., ink),
        text(label.to_string())
            .text_size(11.)
            .font_weight(800)
            .color(ink)
    ]
    .modify_style(|s| s.gap = 2.)
    .cross_axis(CrossAxisAlignment::Center)
    .main_axis(MainAxisAlignment::Center)
    .height(50.)
    .flex(1.)
    .radius(16.)
    .background(if active { p.ink } else { p.card })
    .role(SemanticRole::Button)
    .aria_label(label.to_string())
    .aria_pressed(keel::ui::Checked::from_bool(active))
    .on_press(move |_| press())
}

fn guess_tools(board: BoardUi, p: editorial::Palette, l: shell::Locale) -> Component {
    let hint = board.clone();
    let reset = board.clone();
    row![
        tool(
            "tool-hint",
            icons::Icon::Hint,
            l.t("Hint", "提示", "提示"),
            false,
            p,
            move || {
                let tip = hint
                    .rank
                    .model
                    .borrow()
                    .run
                    .as_ref()
                    .and_then(Run::letter_hint);
                hint.note.set(match tip {
                    Some((i, c)) => format!("{} {} · {c}", l.t("Letter", "第", "第"), i + 1),
                    None => shell::game_copy(hint.page.get().map_or(Game::Five, |k| k.game), l)
                        .1
                        .into(),
                });
            }
        ),
        tool(
            "tool-reset",
            icons::Icon::Reset,
            l.t("Reset", "重設", "重置"),
            false,
            p,
            move || {
                reset.entry.set(String::new());
                reset.note.set(String::new());
            }
        ),
    ]
    .gap(SpaceRole::Xs)
}

fn grid_controls(game: Game, board: BoardUi, p: editorial::Palette, l: shell::Locale) -> Component {
    let sudoku = matches!(game, Game::Sudoku | Game::KillerSudoku);
    let keys: Vec<(&str, Option<u8>)> = match game {
        Game::Sudoku | Game::KillerSudoku => ["1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .into_iter()
            .enumerate()
            .map(|(i, label)| (label, Some(i as u8 + 1)))
            .collect(),
        Game::Duo => vec![("☀", Some(1)), ("☾", Some(2))],
        _ => vec![("♛", Some(1))],
    };
    let notes = board.notes.get() && sudoku;
    let cursor = board.selected.get();
    let press = move |b: &BoardUi, value: Option<u8>| {
        if let Some((r, c)) = cursor {
            change(&b.rank.model, b.note, b.revision, |run| {
                if notes {
                    run.edit_note(r, c, value);
                } else {
                    run.edit(r, c, value);
                }
                Ok(())
            });
        } else {
            b.note.set(
                l.t("Choose a square first.", "先選一格。", "先选一格。")
                    .into(),
            );
        }
    };
    let pad = keys
        .into_iter()
        .map(|(label, value)| {
            let b = board.clone();
            centered(
                text(label.to_string())
                    .text_size(if sudoku { 24. } else { 22. })
                    .font_weight(if sudoku { 600 } else { 800 })
                    .font_family("display")
                    .color(if notes { p.muted } else { p.ink }),
            )
            .height(54.)
            .flex(1.)
            .radius(12.)
            .background(p.card)
            .role(SemanticRole::Button)
            .aria_label(label.to_string())
            .on_press(move |_| press(&b, value))
        })
        .collect::<Vec<_>>();
    let erase = board.clone();
    let mut pad = pad;
    if !sudoku {
        pad.push(
            col![icons::icon("pad-erase", icons::Icon::Erase, 22., p.ink)]
                .height(54.)
                .flex(1.)
                .radius(12.)
                .background(p.card)
                .main_axis(MainAxisAlignment::Center)
                .cross_axis(CrossAxisAlignment::Center)
                .role(SemanticRole::Button)
                .aria_label("⌫")
                .on_press(move |_| press(&erase, None)),
        );
    }
    let undo = board.clone();
    let check = board.clone();
    let hint = board.clone();
    let reset = board.clone();
    let clear = board.clone();
    let mode = board.notes;
    let mut tools = vec![tool(
        "tool-undo",
        icons::Icon::Undo,
        l.t("Undo", "復原", "撤销"),
        false,
        p,
        move || {
            change(&undo.rank.model, undo.note, undo.revision, |run| {
                run.undo();
                Ok(())
            });
        },
    )];
    if sudoku {
        tools.push(tool(
            "tool-erase",
            icons::Icon::Erase,
            l.t("Erase", "清除", "清除"),
            false,
            p,
            move || press(&clear, None),
        ));
        tools.push(tool(
            "tool-notes",
            icons::Icon::Notes,
            l.t("Notes", "筆記", "笔记"),
            notes,
            p,
            move || mode.update(|on| *on = !*on),
        ));
    }
    tools.push(tool(
        "tool-hint",
        icons::Icon::Hint,
        l.t("Hint", "提示", "提示"),
        false,
        p,
        move || {
            let mut placed = None;
            change(&hint.rank.model, hint.note, hint.revision, |run| {
                placed = run.hint();
                Ok(())
            });
            match placed {
                Some(at) => hint.selected.set(Some(at)),
                None => hint.note.set(shell::game_copy(game, l).1.into()),
            }
        },
    ));
    tools.push(tool(
        "tool-reset",
        icons::Icon::Reset,
        l.t("Reset", "重設", "重置"),
        false,
        p,
        move || {
            change(&reset.rank.model, reset.note, reset.revision, |run| {
                run.reset();
                Ok(())
            });
        },
    ));
    let mut rows = vec![keel::ui::row(tools).gap(SpaceRole::Xs)];
    if sudoku {
        rows.push(keel::ui::row(pad).modify_style(|s| s.gap = 4.));
    } else {
        rows.push(keel::ui::row(pad).modify_style(|s| s.gap = 6.));
    }
    rows.push(primary(l.t("Check", "檢查", "检查")).on_press(move |_| {
        if change(&check.rank.model, check.note, check.revision, Run::check) {
            check.rank.finish_if_queued();
        }
    }));
    column(rows).gap(SpaceRole::Sm)
}

#[cfg(test)]
mod tests;

#[derive(Clone)]
enum Play {
    Guess(String),
    Extra(crate::boards::Action),
}
enum Reply {
    Open(BoardKey),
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
    fn open(&self, key: BoardKey) {
        let difficulty =
            if puzzled_core::puzzle_play::generate::DIFFICULTY_GAMES.contains(&key.game.slug()) {
                "easy"
            } else {
                ""
            };
        self.send(
            Daily::Open {
                game: key.game.slug().into(),
                difficulty: difficulty.into(),
                day: key.day.to_string(),
            },
            Reply::Open(key),
        );
    }
    fn take(&self, id: u64) -> Option<Reply> {
        let mut next = self.next.borrow_mut();
        if next.as_ref()?.0 != id {
            return None;
        }
        self.pending.set(false);
        next.take().map(|(_, r)| r)
    }
    fn abandon(&self) {
        self.next.borrow_mut().take();
        self.pending.set(false);
    }
    fn cancel_open(&self) -> bool {
        let mut next = self.next.borrow_mut();
        if !matches!(next.as_ref(), Some((_, Reply::Open(_)))) {
            return false;
        }
        next.take();
        self.pending.set(false);
        true
    }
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
