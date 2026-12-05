//! Tryit's visual system and its three home surfaces: Today, Archive, Stats.
//!
//! Colours come from `brand/tokens.json` (paper, card, ink, muted, border,
//! accent). Each game carries one identity colour (see `catalog`). Every
//! tappable row is one press target with a stable label.
use super::{
    catalog::*,
    icons::{Icon, flame, icon},
    shell::{Locale, Screen},
    *,
};
use chrono::{Datelike, NaiveDate};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Palette {
    pub dark: bool,
    /// Page ground.
    pub paper: Srgba,
    /// Raised surfaces: grouped lists, the tab bar, keys.
    pub card: Srgba,
    pub ink: Srgba,
    pub muted: Srgba,
    /// Tonal fill for secondary controls and empty squares.
    pub tray: Srgba,
    pub line: Srgba,
    /// Text that carries the accent.
    pub accent_text: Srgba,
    /// Solved / correct.
    pub success: Srgba,
}

pub(super) fn hex(rgb: u32) -> Srgba {
    Srgba::rgb(
        ((rgb >> 16) & 255) as f32 / 255.,
        ((rgb >> 8) & 255) as f32 / 255.,
        (rgb & 255) as f32 / 255.,
    )
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        let [paper, card, ink, muted, tray, line, accent_text, success] = if dark {
            [
                0x121110, 0x1C1B18, 0xF2EEE6, 0xAAA396, 0x2A2824, 0x2F2C27, 0xF7CF73, 0x5FD39A,
            ]
        } else {
            [
                0xF7F4EE, 0xFFFFFF, 0x1A1712, 0x5F584C, 0xEDE8DE, 0xE4DED2, 0x6E4A00, 0x17834F,
            ]
        }
        .map(hex);
        Self {
            dark,
            paper,
            card,
            ink,
            muted,
            tray,
            line,
            accent_text,
            success,
        }
    }
    pub fn theme(self) -> std::sync::Arc<keel::ui::Theme> {
        use std::sync::{Arc, OnceLock};
        static LIGHT: OnceLock<Arc<keel::ui::Theme>> = OnceLock::new();
        static DARK: OnceLock<Arc<keel::ui::Theme>> = OnceLock::new();
        let slot = if self.dark { &DARK } else { &LIGHT };
        Arc::clone(slot.get_or_init(|| {
            let mut t = if self.dark {
                keel::ui::Theme::dark()
            } else {
                keel::ui::Theme::light()
            };
            t.background = self.paper;
            t.surface = self.card;
            t.surface_high = self.tray;
            t.on_surface = self.ink;
            t.on_surface_variant = self.muted;
            t.primary = self.ink;
            t.on_primary = self.paper;
            t.secondary = self.tray;
            t.on_secondary = self.ink;
            t.accent = self.tray;
            t.on_accent = self.ink;
            t.outline = self.line;
            t.ring = if self.dark {
                hex(0x7EA6FF)
            } else {
                hex(0x2458D6)
            };
            t.link = Some(self.accent_text);
            Arc::new(t)
        }))
    }
    /// Tonal secondary control.
    pub fn control(self, label: impl Into<String>) -> Component {
        secondary(label)
            .height(48.)
            .radius(14.)
            .background(self.tray)
            .color(self.ink)
            .font_weight(700)
    }
    /// Primary action: ink capsule, paper text (brand: ink is the action fill).
    pub fn action(self, label: &str) -> Component {
        button(label)
            .height(52.)
            .radius(26.)
            .font_weight(800)
            .text_size(16.)
            .background(self.ink)
            .color(self.paper)
    }
    /// A grouped surface: rows separated by hairlines.
    pub fn group(self, rows: Vec<Component>) -> Component {
        let mut items = Vec::with_capacity(rows.len() * 2);
        for (i, row) in rows.into_iter().enumerate() {
            if i > 0 {
                items.push(
                    empty()
                        .height(1.)
                        .background(self.line)
                        .margin(keel::ui::EdgeInsets::only(76., 0., 0., 0.)),
                );
            }
            items.push(row);
        }
        column(items).radius(22.).background(self.card).clip(true)
    }
    pub fn eyebrow(self, label: impl Into<String>) -> Component {
        text(label.into())
            .text_size(13.)
            .font_weight(700)
            .color(self.muted)
    }
}

pub(super) fn display(label: impl Into<String>, size: f32) -> Component {
    heading(label.into())
        .text_size(size)
        .font_weight(800)
        .font_family("display")
}

pub(super) fn date_string(day: NaiveDate, l: Locale) -> String {
    match l {
        Locale::En => day.format("%a, %b %-d").to_string(),
        _ => format!(
            "{}月{}日 · {}",
            day.month(),
            day.day(),
            ["週一", "週二", "週三", "週四", "週五", "週六", "週日"]
                [day.weekday().num_days_from_monday() as usize]
        ),
    }
}

fn long_date(day: NaiveDate, l: Locale) -> String {
    match l {
        Locale::En => day.format("%A, %B %-d").to_string(),
        _ => date_string(day, l),
    }
}

/// The game's answer-free miniature, drawn in ink and paper on its colour.
fn art(edition: &Edition, size: f32) -> Component {
    let gap = (size * 0.18).max(1.5);
    column(
        edition
            .art
            .iter()
            .map(|line| {
                keel::ui::row(
                    line.split_whitespace()
                        .map(|token| {
                            let (glyph, fill) = match token {
                                "0" => ("", Srgba::rgb(0., 0., 0.).with_alpha(0.)),
                                "#" => ("", INK.with_alpha(0.45)),
                                "+" => ("", INK),
                                "_" => ("", Srgba::WHITE.with_alpha(0.55)),
                                x => (x, Srgba::WHITE.with_alpha(0.94)),
                            };
                            col![
                                text(glyph)
                                    .text_size(size * 0.6)
                                    .font_weight(800)
                                    .color(INK)
                            ]
                            .height(size)
                            .width(size)
                            .radius(size * 0.24)
                            .background(fill)
                            .main_axis(MainAxisAlignment::Center)
                            .cross_axis(CrossAxisAlignment::Center)
                        })
                        .collect::<Vec<_>>(),
                )
                .modify_style(move |s| s.gap = gap)
            })
            .collect::<Vec<_>>(),
    )
    .modify_style(move |s| s.gap = gap)
}

/// A game's app-icon tile.
fn badge(edition: &Edition, side: f32) -> Component {
    col![art(edition, side * 0.17)]
        .width(side)
        .height(side)
        .radius(side * 0.27)
        .background(hex(edition.color))
        .main_axis(MainAxisAlignment::Center)
        .cross_axis(CrossAxisAlignment::Center)
}

pub(super) fn streak_badge(streak: u64, p: Palette) -> Component {
    row![
        flame(
            &format!("streak-flame-{streak}"),
            17.,
            hex(0xE0641C),
            hex(0xF9BA4C)
        ),
        text(streak.to_string())
            .text_size(15.)
            .font_weight(800)
            .tabular_numbers(true)
            .color(p.ink)
    ]
    .cross_axis(CrossAxisAlignment::Center)
    .gap(SpaceRole::Xs)
    .pad(SpaceRole::Sm)
    .height(36.)
    .radius(18.)
    .background(p.card)
    .aria_label(format!("{streak} day streak"))
}

pub(super) fn result_tiles(run: &Run) -> Component {
    let marks = run.share_marks();
    let rows = marks
        .into_iter()
        .map(|line| {
            let description = line
                .iter()
                .map(|mark| mark.label())
                .collect::<Vec<_>>()
                .join(", ");
            keel::ui::row(
                line.into_iter()
                    .map(|mark| {
                        let color = match mark {
                            Mark::Correct => 0x2FB27A,
                            Mark::Present => 0xF4B42A,
                            Mark::Absent => 0x8A8378,
                        };
                        empty()
                            .width(22.)
                            .height(22.)
                            .radius(6.)
                            .background(hex(color))
                    })
                    .collect::<Vec<_>>(),
            )
            .modify_style(|s| s.gap = 5.)
            .aria_label(description)
        })
        .collect::<Vec<_>>();
    column(rows)
        .modify_style(|s| s.gap = 5.)
        .aria_label("Spoiler-free result pattern")
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Play,
    Resume,
    Solved(Option<u64>),
    Played,
    Practice,
}

impl State {
    fn label(self, l: Locale) -> String {
        match self {
            Self::Play => l.t("Play", "開始", "开始").into(),
            Self::Resume => l.t("Resume", "繼續", "继续").into(),
            Self::Solved(Some(ms)) => format!("✓ {}", duration(ms)),
            Self::Solved(None) => "✓".into(),
            Self::Played => l.t("Played", "已玩", "已玩").into(),
            Self::Practice => l.t("Practice", "練習", "练习").into(),
        }
    }
    fn chip(self, l: Locale, p: Palette) -> Component {
        let (fill, ink) = match self {
            Self::Play | Self::Practice => (p.tray, p.ink),
            Self::Resume => (hex(0xF4B42A), INK),
            Self::Solved(_) => (p.success.with_alpha(0.16), p.success),
            Self::Played => (p.tray, p.muted),
        };
        text(self.label(l))
            .text_size(14.)
            .font_weight(800)
            .tabular_numbers(true)
            .color(ink)
            .text_align(TextAlign::Center)
            .pad(SpaceRole::Sm)
            .width(78.)
            .radius(16.)
            .background(fill)
    }
}

fn state(journal: &Journal, status: &Snapshot, day: NaiveDate, game: Game) -> State {
    if let Some((won, millis)) = status
        .completion(day, game)
        .or_else(|| journal.completion(day, game))
    {
        return if won {
            State::Solved(millis)
        } else {
            State::Played
        };
    }
    if journal.has_daily(day, game) || status.picked(day, game) || journal.has_practice(day, game) {
        State::Resume
    } else {
        State::Play
    }
}

pub(super) fn duration(ms: u64) -> String {
    let seconds = (ms / 1000).max(1);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

type Open = Rc<dyn Fn(Game)>;

/// One game row: icon, name, one-line rule, state chip. The whole row is the
/// press target, labelled "{title} · {state}".
fn game_row(ed: &'static Edition, state: State, l: Locale, p: Palette, open: Open) -> Component {
    let title = shell::game_copy(ed.game, l).0;
    let label = state.label(l);
    row![
        badge(ed, 52.),
        col![
            text(title)
                .font_family("display")
                .font_weight(800)
                .text_size(17.)
                .color(p.ink),
            text(ed.line(l)).text_size(13.).color(p.muted).max_lines(1),
        ]
        .modify_style(|s| s.gap = 2.)
        .flex(1.),
        state.chip(l, p),
    ]
    .gap(SpaceRole::Md)
    .cross_axis(CrossAxisAlignment::Center)
    .pad(SpaceRole::Sm)
    .min_height(72.)
    .role(SemanticRole::Button)
    .aria_label(format!("{title} · {label}"))
    .on_press(move |_| open(ed.game))
}

fn section(title: &str, count: usize, l: Locale, p: Palette) -> Component {
    row![
        display(title, 21.).color(p.ink).flex(1.),
        text(format!("{count} {}", l.t("games", "款", "款")))
            .text_size(13.)
            .font_weight(700)
            .color(p.muted)
    ]
    .cross_axis(CrossAxisAlignment::Center)
    .margin(keel::ui::EdgeInsets::only(4., 14., 4., 0.))
}

fn shelf(l: Locale, p: Palette, state: impl Fn(Game) -> State, open: Open) -> Vec<Component> {
    let mut out = Vec::new();
    for filter in [
        Filter::Words,
        Filter::Logic,
        Filter::Numbers,
        Filter::Spatial,
    ] {
        let games: Vec<_> = EDITIONS.iter().filter(|ed| ed.filter == filter).collect();
        out.push(section(filter.label(l), games.len(), l, p));
        out.push(
            p.group(
                games
                    .into_iter()
                    .map(|ed| game_row(ed, state(ed.game), l, p, open.clone()))
                    .collect(),
            ),
        );
    }
    out
}

fn progress_bar(done: usize, total: usize, p: Palette) -> Component {
    let done = done.min(total);
    let fill = if done == 0 {
        empty()
    } else {
        empty()
            .flex(done as f32)
            .height(8.)
            .radius(4.)
            .background(hex(0xF4B42A))
    };
    let rest = if done == total {
        empty()
    } else {
        empty().flex((total - done) as f32).height(8.)
    };
    row![fill, rest]
        .height(8.)
        .radius(4.)
        .background(p.tray)
        .clip(true)
}

pub(super) struct Today<'a> {
    pub journal: &'a Journal,
    pub status: &'a Snapshot,
    pub day: NaiveDate,
    pub open: Open,
}

pub(super) fn today(v: Today<'_>, l: Locale, p: Palette) -> Component {
    let ed = spotlight(v.day);
    let picks = v
        .status
        .pick_count(v.day)
        .unwrap_or_else(|| v.journal.daily_count(v.day));
    let title = shell::game_copy(ed.game, l).0;
    let spot = v.open.clone();
    let hero_state = state(v.journal, v.status, v.day, ed.game);
    let solved = Game::ALL
        .into_iter()
        .filter(|&g| matches!(state(v.journal, v.status, v.day, g), State::Solved(_)))
        .count();
    let hero_cta = match hero_state {
        State::Play => l.t("Play", "開始", "开始").to_string(),
        other => other.label(l),
    };
    let header = row![
        col![
            p.eyebrow(long_date(v.day, l)),
            display(l.t("Today", "今日", "今日"), 36.).color(p.ink)
        ]
        .flex(1.),
        streak_badge(v.status.streak.unwrap_or_default(), p),
    ]
    .cross_axis(CrossAxisAlignment::End);
    let hero = col![
        row![
            text(l.t("TODAY'S PICK", "今日推介", "今日推荐"))
                .text_size(12.)
                .font_weight(800)
                .color(INK.with_alpha(0.72)),
            text(format!("· {} {}", ed.mins, l.t("min", "分鐘", "分钟")))
                .text_size(12.)
                .font_weight(800)
                .color(INK.with_alpha(0.72)),
        ]
        .gap(SpaceRole::Xs),
        row![
            col![
                display(title, 34.).color(INK),
                text(ed.line(l)).text_size(15.).color(INK.with_alpha(0.78)),
            ]
            .modify_style(|s| s.gap = 2.)
            .flex(1.),
            art(ed, 17.),
        ]
        .gap(SpaceRole::Md)
        .cross_axis(CrossAxisAlignment::Center),
        row![
            text(hero_cta.clone())
                .font_weight(800)
                .text_size(16.)
                .color(hex(0xF7F4EE)),
            icon("hero-go", Icon::Forward, 18., hex(0xF7F4EE)),
        ]
        .gap(SpaceRole::Xs)
        .cross_axis(CrossAxisAlignment::Center)
        .main_axis(MainAxisAlignment::Center)
        .height(50.)
        .radius(25.)
        .background(INK),
    ]
    .gap(SpaceRole::Md)
    .pad(SpaceRole::Lg)
    .radius(28.)
    .background(hex(ed.color))
    .role(SemanticRole::Button)
    .aria_label(format!("{title} · {hero_cta} · Spotlight"))
    .on_press(move |_| spot(ed.game));
    let summary = col![
        row![
            text(format!(
                "{solved} {} 19 {}",
                l.t("of", "/", "/"),
                l.t("solved today", "今日已解", "今日已解")
            ))
            .font_weight(800)
            .text_size(15.)
            .tabular_numbers(true)
            .color(p.ink)
            .flex(1.),
            text(format!(
                "{} {}",
                3u8.saturating_sub(picks),
                l.t("free picks left", "次免費名額", "次免费名额")
            ))
            .text_size(13.)
            .font_weight(700)
            .color(p.muted)
            .aria_label(format!("{picks} of 3 free daily picks used")),
        ]
        .cross_axis(CrossAxisAlignment::Center),
        progress_bar(solved, 19, p),
    ]
    .gap(SpaceRole::Sm)
    .pad(SpaceRole::Md)
    .radius(22.)
    .background(p.card);
    let mut parts = vec![header, hero, summary];
    parts.extend(shelf(
        l,
        p,
        |game| state(v.journal, v.status, v.day, game),
        v.open,
    ));
    column(parts).gap(SpaceRole::Md)
}

pub(super) fn tabs(
    current: Screen,
    next: Signal<Screen, Write>,
    l: Locale,
    p: Palette,
) -> Component {
    let tabs = [
        (Screen::Today, Icon::Today, l.t("Today", "今日", "今日")),
        (
            Screen::Archive,
            Icon::Archive,
            l.t("Archive", "檔案", "档案"),
        ),
        (Screen::Stats, Icon::Stats, l.t("Stats", "紀錄", "记录")),
    ];
    col![
        empty().height(1.).background(p.line),
        keel::ui::row(
            tabs.into_iter()
                .map(|(key, glyph, label)| {
                    let selected = current == key
                        || (key == Screen::Stats
                            && matches!(
                                current,
                                Screen::Settings | Screen::Account | Screen::Delete
                            ));
                    let ink = if selected { p.ink } else { p.muted };
                    col![
                        icon(&format!("tab-{label}"), glyph, 24., ink),
                        text(label).text_size(11.).font_weight(800).color(ink)
                    ]
                    .cross_axis(CrossAxisAlignment::Center)
                    .main_axis(MainAxisAlignment::Center)
                    .modify_style(|s| s.gap = 3.)
                    .height(54.)
                    .flex(1.)
                    .role(SemanticRole::Button)
                    .aria_label(label)
                    .aria_pressed(keel::ui::Checked::from_bool(selected))
                    .on_press(move |_| next.set(key))
                })
                .collect::<Vec<_>>()
        )
        .pad(SpaceRole::Xs)
    ]
    .background(p.card)
}

pub(super) struct Archive<'a> {
    pub today: NaiveDate,
    pub selection: Signal<Option<NaiveDate>, Write>,
    pub day: Option<NaiveDate>,
    pub journal: &'a Journal,
    pub open: Open,
    pub plus: Rc<dyn Fn()>,
}

pub(super) fn archive(view: Archive<'_>, l: Locale, p: Palette) -> Component {
    let Archive {
        today,
        selection,
        day,
        journal,
        open,
        plus,
    } = view;
    let dates = (1..=30)
        .rev()
        .filter_map(|ago| today.checked_sub_days(chrono::Days::new(ago)))
        .collect::<Vec<_>>();
    let period = dates
        .first()
        .zip(dates.last())
        .map(|(&from, &to)| match l {
            Locale::En => format!("{} – {}", from.format("%b %-d"), to.format("%b %-d")),
            _ => format!(
                "{}月{}日 – {}月{}日",
                from.month(),
                from.day(),
                to.month(),
                to.day()
            ),
        })
        .unwrap_or_default();
    let mut cells = vec![];
    if let Some(date) = dates.first() {
        for _ in 0..date.weekday().num_days_from_monday() {
            cells.push(empty().flex(1.).height(44.));
        }
    }
    cells.extend(dates.into_iter().map(|date| {
        let active = day == Some(date);
        let played = Game::ALL.into_iter().any(|g| journal.has_practice(date, g));
        let (fill, ink) = if active {
            (p.ink, p.paper)
        } else {
            (Srgba::rgb(0., 0., 0.).with_alpha(0.), p.ink)
        };
        col![
            text(date.day().to_string())
                .text_size(16.)
                .font_weight(if active { 800 } else { 600 })
                .tabular_numbers(true)
                .color(ink),
            empty()
                .width(5.)
                .height(5.)
                .radius(2.5)
                .background(if played {
                    hex(0xF4B42A)
                } else {
                    Srgba::rgb(0., 0., 0.).with_alpha(0.)
                }),
        ]
        .modify_style(|s| s.gap = 1.)
        .cross_axis(CrossAxisAlignment::Center)
        .main_axis(MainAxisAlignment::Center)
        .height(44.)
        .flex(1.)
        .radius(22.)
        .background(fill)
        .role(SemanticRole::Button)
        .aria_label(date_string(date, l))
        .aria_pressed(keel::ui::Checked::from_bool(active))
        .on_press(move |_| selection.set(Some(date)))
    }));
    while cells.len() % 7 != 0 {
        cells.push(empty().flex(1.).height(44.));
    }
    let week = match l {
        Locale::En => ["M", "T", "W", "T", "F", "S", "S"],
        _ => ["一", "二", "三", "四", "五", "六", "日"],
    };
    let mut rows = vec![keel::ui::row(week.map(|d| {
        text(d)
            .flex(1.)
            .text_align(TextAlign::Center)
            .text_size(12.)
            .font_weight(700)
            .color(p.muted)
    }))];
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        rows.push(
            keel::ui::row(cells.by_ref().take(7).collect::<Vec<_>>()).modify_style(|s| s.gap = 2.),
        );
    }
    let calendar = col![
        text(period).font_weight(800).text_size(15.).color(p.ink),
        column(rows).modify_style(|s| s.gap = 4.),
    ]
    .gap(SpaceRole::Sm)
    .pad(SpaceRole::Md)
    .radius(22.)
    .background(p.card);
    let plus = row![
        col![
            text("Tryit Plus")
                .font_weight(800)
                .text_size(16.)
                .color(INK),
            text(l.t(
                "Every daily, every day. No ads, ever.",
                "每日所有謎題，永不賣廣告。",
                "每日全部谜题，永无广告。"
            ))
            .text_size(13.)
            .color(INK.with_alpha(0.78)),
        ]
        .modify_style(|s| s.gap = 2.)
        .flex(1.),
        icon("plus-go", Icon::Forward, 20., INK),
    ]
    .cross_axis(CrossAxisAlignment::Center)
    .pad(SpaceRole::Md)
    .radius(22.)
    .background(hex(0xF4B42A))
    .role(SemanticRole::Button)
    .aria_label(l.t("Explore Tryit Plus", "探索 Tryit Plus", "探索 Tryit Plus"))
    .on_press(move |_| plus());
    let mut parts = vec![
        col![
            p.eyebrow(l.t("Past 30 days", "過去 30 日", "过去 30 天")),
            display(l.t("Archive", "檔案", "档案"), 36.).color(p.ink),
        ],
        calendar,
    ];
    match day {
        Some(date) => {
            parts.push(
                col![
                    display(date_string(date, l), 22.).color(p.ink),
                    text(l.t(
                        "Practice editions work offline and don't affect your streak.",
                        "練習版可離線遊玩，不影響連勝。",
                        "练习版可离线游玩，不影响连胜。"
                    ))
                    .text_size(13.)
                    .color(p.muted),
                ]
                .modify_style(|s| s.gap = 2.)
                .margin(keel::ui::EdgeInsets::only(4., 6., 4., 0.)),
            );
            parts.extend(shelf(l, p, |_| State::Practice, open));
        }
        None => parts.push(
            text(l.t(
                "Choose a date to play its practice set.",
                "選擇日期，即可玩當天的練習版。",
                "选择日期，即可玩当天的练习版。",
            ))
            .text_size(14.)
            .color(p.muted)
            .text_align(TextAlign::Center),
        ),
    }
    parts.push(plus);
    column(parts).gap(SpaceRole::Md)
}

pub(super) fn preview(game: Game) -> Component {
    EDITIONS
        .iter()
        .find(|ed| ed.game == game)
        .map_or_else(empty, |ed| {
            col![art(ed, 28.)]
                .pad(SpaceRole::Lg)
                .radius(28.)
                .background(hex(ed.color))
                .cross_axis(CrossAxisAlignment::Center)
        })
}

fn tile_stat(value: String, label: &str, p: Palette) -> Component {
    col![
        text(value)
            .font_family("display")
            .font_weight(800)
            .text_size(28.)
            .tabular_numbers(true)
            .color(p.ink),
        text(label.to_string())
            .text_size(13.)
            .font_weight(700)
            .color(p.muted),
    ]
    .modify_style(|s| s.gap = 2.)
    .pad(SpaceRole::Md)
    .flex(1.)
    .radius(22.)
    .background(p.card)
}

pub(super) struct Summary {
    pub practice_streak: u32,
    pub solved_today: usize,
}

pub(super) fn stats(
    status: &Snapshot,
    summary: Summary,
    l: Locale,
    p: Palette,
    tab: Signal<Screen, Write>,
) -> Component {
    let records = status.records.as_ref();
    let streak = status.streak.unwrap_or_default();
    let hero = row![
        col![
            text(l.t("DAILY STREAK", "每日連勝", "每日连胜"))
                .font_weight(800)
                .text_size(12.)
                .color(INK.with_alpha(0.72)),
            row![
                display(streak.to_string(), 54.).color(INK),
                text(if streak == 1 {
                    l.t("day", "日", "天")
                } else {
                    l.t("days", "日", "天")
                })
                .font_weight(800)
                .text_size(17.)
                .color(INK)
            ]
            .gap(SpaceRole::Xs)
            .cross_axis(CrossAxisAlignment::End),
        ]
        .flex(1.),
        flame("stats-flame", 64., hex(0xC4470F), hex(0xFFE08A)),
    ]
    .cross_axis(CrossAxisAlignment::Center)
    .pad(SpaceRole::Lg)
    .radius(28.)
    .background(hex(0xF4B42A))
    .aria_label(format!("{streak} day streak"));
    let items = records
        .and_then(|r| r["games"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let game = Game::ALL
                .into_iter()
                .find(|g| r["gameSlug"].as_str() == Some(g.slug()))?;
            let best = r["bestScore"].as_u64()?;
            let ed = EDITIONS.iter().find(|ed| ed.game == game)?;
            Some(
                row![
                    badge(ed, 36.),
                    text(shell::game_copy(game, l).0)
                        .font_weight(700)
                        .color(p.ink)
                        .flex(1.),
                    text(best.to_string())
                        .font_weight(800)
                        .tabular_numbers(true)
                        .color(p.ink)
                ]
                .gap(SpaceRole::Md)
                .cross_axis(CrossAxisAlignment::Center)
                .pad(SpaceRole::Sm),
            )
        })
        .collect::<Vec<_>>();
    let gear = col![icon("stats-settings", Icon::Gear, 22., p.ink)]
        .width(44.)
        .height(44.)
        .radius(22.)
        .background(p.card)
        .main_axis(MainAxisAlignment::Center)
        .cross_axis(CrossAxisAlignment::Center)
        .role(SemanticRole::Button)
        .aria_label(l.t("Settings", "設定", "设置"))
        .on_press(move |_| tab.set(Screen::Settings));
    col![
        row![
            display(l.t("Stats", "紀錄", "记录"), 36.)
                .color(p.ink)
                .flex(1.),
            gear
        ]
        .cross_axis(CrossAxisAlignment::Center),
        hero,
        row![
            tile_stat(
                format!("{}/19", summary.solved_today),
                l.t("Solved today", "今日已解", "今日已解"),
                p
            ),
            tile_stat(
                summary.practice_streak.to_string(),
                l.t("Practice streak", "練習連勝", "练习连胜"),
                p
            ),
        ]
        .gap(SpaceRole::Sm),
        display(l.t("Personal bests", "個人最佳", "个人最佳"), 21.)
            .color(p.ink)
            .margin(keel::ui::EdgeInsets::only(4., 8., 4., 0.)),
        if items.is_empty() {
            text(l.t(
                "Finish a daily puzzle to start your record.",
                "完成每日謎題，開始建立紀錄。",
                "完成每日谜题，开始建立记录。",
            ))
            .text_size(14.)
            .color(p.muted)
            .pad(SpaceRole::Md)
            .radius(22.)
            .background(p.card)
        } else {
            p.group(items)
        }
    ]
    .gap(SpaceRole::Md)
}

pub(super) fn solved_today(journal: &Journal, status: &Snapshot, day: NaiveDate) -> usize {
    Game::ALL
        .into_iter()
        .filter(|&g| matches!(state(journal, status, day, g), State::Solved(_)))
        .count()
}
