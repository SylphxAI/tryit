#![forbid(unsafe_code)]

mod catalog;
mod editorial;
mod extra;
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
        if self.rank.pending.get() {
            return;
        }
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
                .set("This board couldn't open. Try again or choose another puzzle.".into()),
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
                Err(Error::Offline) => {
                    self.connection_failed.set(true);
                    self.practice(key);
                }
                Err(error) => {
                    self.failure.set(Some(error));
                    self.note.set(match error {
                        Error::UncertainStart => "The start wasn't confirmed. Retry to recover your daily pick, or play a separate practice board.",
                        Error::Rejected(401 | 402 | 403 | 429) => "This daily isn't available with your current access. Tryit Plus or an offline board are available.",
                        _ => "This daily couldn't open. Try again or play offline.",
                    }.into());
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
        let header = row![
            p.control("‹")
                .width(48.)
                .aria_label(l.t("Back to puzzles", "返回謎題", "返回谜题"))
                .on_press(move |_| {
                    if back.rank.pending.get() && !back.rank.cancel_open() {
                        return;
                    }
                    back.page.set(None);
                    back.note.set(String::new());
                }),
            col![
                editorial::display(label.0, 27.),
                text(editorial::date_string(key.day, l))
                    .text_size(12.)
                    .color(p.muted)
            ]
            .flex(1.),
            if self.offline.get() || self.connection_failed.get() {
                text(l.t("Offline", "離線", "离线"))
                    .text_size(12.)
                    .font_weight(800)
                    .pad(SpaceRole::Sm)
                    .radius(14.)
                    .background(p.tray)
            } else if m.run.as_ref().is_some_and(|r| !r.is_daily()) {
                text(l.t("Practice", "練習", "练习"))
                    .text_size(12.)
                    .font_weight(800)
                    .pad(SpaceRole::Sm)
                    .radius(14.)
                    .background(p.tray)
            } else {
                empty()
            },
        ]
        .gap(SpaceRole::Sm)
        .cross_axis(CrossAxisAlignment::Center);
        let inline = status_line(self.note, p);
        let Some(run) = m.run.as_ref() else {
            let retry = self.clone();
            let offline = self.clone();
            let plus = self.rank.world.clone();
            let body = if pending {
                col![
                    editorial::display(label.1, 21.),
                    text(l.t(
                        "Opening today's board…",
                        "正在開啟今日棋盤…",
                        "正在打开今日棋盘…"
                    ))
                    .role(SemanticRole::Status),
                    editorial::preview(game)
                ]
                .gap(SpaceRole::Md)
            } else {
                let upgrade = if matches!(
                    self.failure.get(),
                    Some(crate::api::Error::Rejected(401 | 402 | 403 | 429))
                ) {
                    p.control("Tryit Plus").on_press(move |_| {
                        offline.page.set(None);
                        plus.intent(Service::Native(Intent::Products));
                        tab.set(Screen::Paywall);
                    })
                } else {
                    empty()
                };
                let practice = self.clone();
                col![
                    inline,
                    primary(l.t("Try again", "再試一次", "再试一次"))
                        .on_press(move |_| retry.open(key, false)),
                    p.control(l.t("Play offline", "離線遊玩", "离线游玩"))
                        .on_press(move |_| practice.practice(key)),
                    upgrade
                ]
                .gap(SpaceRole::Sm)
            };
            return col![header, body].gap(SpaceRole::Md).pad(SpaceRole::Md);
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
                p.control(l.t(
                    "Saved on this device · Sign in to sync streak →",
                    "已儲存在此裝置 · 登入同步連勝 →",
                    "已保存到此设备 · 登录同步连胜 →",
                ))
                .text_size(13.)
                .on_press(move |_| {
                    page.set(None);
                    tab.set(Screen::Account);
                })
            } else {
                text(l.t("Saved on this device", "已儲存在此裝置", "已保存到此设备"))
                    .text_size(13.)
                    .color(p.muted)
            };
            return col![
                header,
                col![
                    text(l.t("THE RESULT", "遊戲結果", "游戏结果"))
                        .font_weight(800)
                        .text_size(12.)
                        .color(INK),
                    editorial::display(
                        if result.won {
                            l.t("Nicely solved.", "解得漂亮。", "解得漂亮。")
                        } else {
                            l.t("Good try.", "下次再試。", "下次再试。")
                        },
                        39.
                    )
                    .color(INK),
                    editorial::result_tiles(run),
                    row![
                        streak.map_or_else(empty, editorial::streak_badge),
                        elapsed.map_or_else(empty, |ms| text(editorial::duration(ms))
                            .font_weight(800)
                            .color(INK))
                    ]
                    .gap(SpaceRole::Sm)
                    .cross_axis(CrossAxisAlignment::Center),
                ]
                .gap(SpaceRole::Md)
                .pad(SpaceRole::Md)
                .radius(24.)
                .background(editorial::hex(0x9DE0B5)),
                primary(l.t("Share result", "分享成果", "分享成果"))
                    .on_press(move |_| share.intent(Service::Share(text_to_share.clone()))),
                p.control(l.t(
                    "Next daily puzzle →",
                    "下一個每日謎題 →",
                    "下一个每日谜题 →"
                ))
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
            .pad(SpaceRole::Md);
        }
        let index = Game::ALL
            .iter()
            .position(|g| *g == game)
            .unwrap_or_default();
        let unseen = self.seen.get() & (1 << index) == 0;
        let hint_control = self.clone();
        let hint = if unseen {
            row![
                text(label.1).text_size(13.).color(p.muted).flex(1.),
                p.control("×")
                    .width(46.)
                    .aria_label(l.t("Dismiss hint", "關閉提示", "关闭提示"))
                    .on_press(move |_| hint_control.seen.update(|n| *n |= 1 << index))
            ]
            .cross_axis(CrossAxisAlignment::Center)
            .gap(SpaceRole::Xs)
        } else {
            empty()
        };
        let (puzzle, extra_controls) = if game.uses_base_board() {
            (
                board(
                    run,
                    self.selected.get(),
                    self.selected,
                    p.dark,
                    &self.entry.get(),
                ),
                empty(),
            )
        } else {
            let surface = extra::game(
                run,
                extra::Input {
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
            text(l.t("Checking…", "檢查中…", "检查中…")).role(SemanticRole::Status)
        } else if run.pending().is_some() {
            let r = self.rank.clone();
            primary(l.t("Retry sync", "重試同步", "重试同步"))
                .on_press(move |_| r.finish_if_queued())
        } else if game.guess_field().is_some() {
            let b = self.clone();
            keyboard::entry(
                self.entry,
                &self.rank.model,
                p,
                keyboard::Layout::for_game(game),
                keyboard::marks(run),
                false,
                move |word| b.rank.play(Play::Guess(word), b.note, b.revision),
            )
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
                        .gap(SpaceRole::Xs)
                        .pad(SpaceRole::Sm)
                ]
            )
            .flex(1.),
            col![inline, bottom].gap(SpaceRole::Xs).pad(SpaceRole::Sm),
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
            let filter = signal(catalog::Filter::All);
            let archive_day = signal(None::<chrono::NaiveDate>);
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
                        filter.get(),
                        archive_day.get(),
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
                    current,
                    picked_day,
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
                        let (id, body) = match route {
                            Screen::Today => (
                                "today",
                                editorial::today(
                                    editorial::Today {
                                        journal: &state.journal,
                                        status: &status,
                                        day: today,
                                        filter,
                                        current,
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
                                col![
                                    editorial::stats(&status, state.journal.streak(today), l, p),
                                    shell::settings(
                                        tab,
                                        prefs,
                                        pref,
                                        &status,
                                        world.clone(),
                                        email,
                                        otp
                                    )
                                ]
                                .gap(SpaceRole::Md),
                            ),
                            Screen::Account => (
                                "account",
                                col![
                                    p.control(l.t("‹ Back to Stats", "‹ 返回紀錄", "‹ 返回记录"))
                                        .on_press(move |_| tab.set(Screen::Stats)),
                                    shell::account(tab, l, &status, world.clone(), email, otp),
                                ]
                                .gap(SpaceRole::Md),
                            ),
                            Screen::Delete => {
                                ("delete", shell::delete(tab, l, &status, world.clone()))
                            }
                            Screen::Paywall => {
                                ("plus", shell::paywall(tab, l, &status, world.clone()))
                            }
                        };
                        let message = if matches!(
                            route,
                            Screen::Stats | Screen::Paywall | Screen::Account | Screen::Delete
                        ) && !status.message.is_empty()
                        {
                            text(status.message)
                                .role(SemanticRole::Status)
                                .text_size(13.)
                                .pad(SpaceRole::Sm)
                                .background(p.tray)
                                .radius(10.)
                        } else {
                            empty()
                        };
                        col![
                            scroll(
                                id,
                                0.,
                                vec![
                                    col![
                                        message,
                                        body,
                                        if route == Screen::Stats {
                                            empty().height(28.)
                                        } else {
                                            empty()
                                        }
                                    ]
                                    .gap(SpaceRole::Xs)
                                    .pad(SpaceRole::Md)
                                ]
                            )
                            .flex(1.),
                            editorial::tabs(route, tab, l, p)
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
        .height(54.)
        .radius(12.)
        .background(AMBER)
        .modify_style(|s| s.foreground = Some(INK.into()))
}

fn secondary(label: impl Into<String>) -> Component {
    button(label.into())
        .kind(keel::ui::ButtonKind::Secondary)
        .height(48.)
        .radius(12.)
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
    dark: bool,
    entry: &str,
) -> Component {
    if run.game.guess_field().is_some() {
        let cols = if run.game == Game::Five { 5 } else { 8 };
        let rows = (0..6)
            .map(|row_idx| {
                let guess = run.guesses().get(row_idx);
                let letters: Vec<char> = guess
                    .map(|guess| guess.text.chars().collect())
                    .unwrap_or_else(|| {
                        if row_idx == run.guesses().len() {
                            entry.chars().collect()
                        } else {
                            Vec::new()
                        }
                    });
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
                            .height(if cols == 5 { 44. } else { 35. })
                            .width(if cols == 5 { 47. } else { 35. })
                            .radius(7.)
                            .background(fill)
                            .modify_style(|s| s.foreground = Some(ink.into()))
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
                keel::ui::row(tiles).gap(SpaceRole::Xs)
            })
            .collect::<Vec<_>>();
        return column(rows).gap(SpaceRole::Xs);
    }
    let grid = run.grid();
    let size = grid.len();
    let p = editorial::Palette::new(dark);
    let sudoku = matches!(run.game, Game::Sudoku | Game::KillerSudoku);
    let side = match size {
        9 => 34.,
        8 => 39.,
        7 => 44.,
        _ => 46.,
    };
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
                    let pencils = value.is_none().then(|| run.notes(r, c)).filter(|n| *n != 0);
                    if let Some(bits) = pencils {
                        glyph = (1..=9)
                            .filter(|n| bits & (1 << n) != 0)
                            .map(|n| n.to_string())
                            .collect::<String>();
                    }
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
                    let tile = col![
                        text(glyph)
                            .text_size(if pencils.is_some() { 8. } else { 15. })
                            .font_weight(800)
                            .color(ink)
                    ]
                    .cross_axis(CrossAxisAlignment::Center)
                    .main_axis(MainAxisAlignment::Center)
                    .role(SemanticRole::Button)
                    .height(side)
                    .width(side)
                    .radius(5.)
                    .background(fill)
                    .modify_style(|s| {
                        s.foreground = Some(ink.into());
                        s.padding = Default::default();
                        if sudoku {
                            s.border = Some(p.line.into());
                            s.border_width = 1.;
                        }
                    })
                    .aria_label(label)
                    .on_press(move |_| {
                        selected.set(Some((r, c)));
                    });
                    if sudoku && (c % 3 == 2 && c < size - 1) {
                        tile.margin(keel::ui::EdgeInsets::only(0., 0., 4., 0.))
                    } else {
                        tile
                    }
                })
                .collect::<Vec<_>>();
            let row = keel::ui::row(cells).modify_style(|s| s.gap = 2.);
            if sudoku && (r % 3 == 2 && r < size - 1) {
                row.margin(keel::ui::EdgeInsets::only(0., 0., 0., 4.))
            } else {
                row
            }
        })
        .collect::<Vec<_>>();
    let board = column(rows).modify_style(|s| s.gap = 2.);
    if sudoku {
        board.pad(SpaceRole::Xs).radius(9.).background(p.tray)
    } else {
        board
    }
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
    let pad = keys
        .into_iter()
        .chain([("⌫", None)])
        .map(|(label, value)| {
            let b = board.clone();
            p.control(label).flex(1.).text_size(15.).on_press(move |_| {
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
            })
        })
        .collect::<Vec<_>>();
    let undo = board.clone();
    let check = board.clone();
    let hint = board.clone();
    let mode = board.notes;
    let mut pad = pad.into_iter();
    let first = keel::ui::row(pad.by_ref().take(5).collect::<Vec<_>>()).gap(SpaceRole::Xs);
    let second = if sudoku {
        keel::ui::row(pad.collect::<Vec<_>>()).gap(SpaceRole::Xs)
    } else {
        empty()
    };
    col![
        first,
        second,
        row![
            p.control(l.t("Undo", "復原", "撤销")).on_press(move |_| {
                change(&undo.rank.model, undo.note, undo.revision, |run| {
                    run.undo();
                    Ok(())
                });
            }),
            if sudoku {
                p.control(if notes {
                    l.t("Notes on", "筆記開", "笔记开")
                } else {
                    l.t("Notes", "筆記", "笔记")
                })
                .on_press(move |_| mode.update(|on| *on = !*on))
            } else {
                empty()
            },
            p.control(l.t("Hint", "提示", "提示"))
                .on_press(move |_| hint.note.set(shell::game_copy(game, l).1.into())),
            primary(l.t("Check", "檢查", "检查"))
                .flex(1.)
                .on_press(move |_| {
                    if change(&check.rank.model, check.note, check.revision, Run::check) {
                        check.rank.finish_if_queued();
                    }
                })
        ]
        .gap(SpaceRole::Xs),
    ]
    .gap(SpaceRole::Xs)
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
