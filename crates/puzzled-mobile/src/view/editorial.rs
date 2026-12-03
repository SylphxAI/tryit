use super::{
    catalog::*,
    shell::{Locale, Screen},
    *,
};
use chrono::{Datelike, NaiveDate};

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub dark: bool,
    pub paper: Srgba,
    pub ink: Srgba,
    pub muted: Srgba,
    pub tray: Srgba,
    pub line: Srgba,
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
        let [paper, ink, muted, tray, line] = if dark {
            [0x000000, 0xF8F3EC, 0xBDB4A6, 0x161512, 0x3D3832]
        } else {
            [0xFCFAF5, 0x171512, 0x575148, 0xEFEAE0, 0xD5C9B9]
        }
        .map(hex);
        Self {
            dark,
            paper,
            ink,
            muted,
            tray,
            line,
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
            t.surface = self.paper;
            t.surface_high = self.tray;
            t.on_surface = self.ink;
            t.on_surface_variant = self.muted;
            t.primary = AMBER;
            t.on_primary = INK;
            t.secondary = self.tray;
            t.on_secondary = self.ink;
            t.accent = self.tray;
            t.on_accent = self.ink;
            t.outline = self.line;
            t.ring = if self.dark { AMBER } else { hex(0x825615) };
            t.link = Some(if self.dark { AMBER } else { hex(0x73501B) });
            Arc::new(t)
        }))
    }
    pub fn control(self, label: impl Into<String>) -> Component {
        secondary(label)
            .height(48.)
            .radius(12.)
            .background(self.tray)
            .color(self.ink)
            .font_weight(700)
    }
    pub fn pill(self, label: &str, active: bool) -> Component {
        let (fill, ink) = match (active, self.dark) {
            (true, false) => (INK, Srgba::WHITE),
            (true, true) => (self.ink, INK),
            (false, _) => (self.tray, self.ink),
        };
        self.control(label)
            .background(fill)
            .color(ink)
            .radius(24.)
            .aria_pressed(keel::ui::Checked::from_bool(active))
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

fn art(edition: &Edition, size: f32) -> Component {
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
                                "#" => ("", hex(0x514339)),
                                "+" => ("", INK),
                                "_" => ("", hex(0xF9F3E8)),
                                x => (x, hex(0xFCF8ED)),
                            };
                            col![
                                text(glyph)
                                    .text_size(size * 0.62)
                                    .font_weight(800)
                                    .color(INK)
                            ]
                            .height(size)
                            .width(size)
                            .radius(size * 0.22)
                            .background(fill)
                            .main_axis(MainAxisAlignment::Center)
                            .cross_axis(CrossAxisAlignment::Center)
                        })
                        .collect::<Vec<_>>(),
                )
                .modify_style(|s| s.gap = 3.)
            })
            .collect::<Vec<_>>(),
    )
    .modify_style(|s| s.gap = 3.)
}

fn flame() -> Component {
    use keel::{
        ui::kit::paint_canvas,
        vector::{Path, PathDraw},
    };
    fn shape(d: &str, fill: Srgba) -> Option<keel::paint::PaintOp> {
        Some(PathDraw::fill(Path::from_svg(d).ok()?, fill).into())
    }
    let ops = [
        shape("M 9 1 C 15 4 17 8 16 11 C 19 9 20 7 20 7 C 24 15 20 23 12 23 C 6 23 2 19 2 14 C 2 10 5 7 6 6 C 6 10 8 10 8 10 C 10 7 10 4 9 1 Z", hex(0x8B360B)),
        shape("M 12 13 C 14 16 17 17 16 20 C 15 22 10 23 9 20 C 8 18 10 15 12 13 Z", hex(0xF9BA4C)),
    ].into_iter().flatten().collect::<Vec<_>>();
    paint_canvas("streak-flame", Vec2::new(24., 24.), signal(ops))
        .build()
        .width(18.)
        .height(18.)
}

pub(super) fn streak_badge(streak: u64) -> Component {
    row![
        flame(),
        text(streak.to_string())
            .text_size(16.)
            .font_weight(800)
            .color(INK)
    ]
    .cross_axis(CrossAxisAlignment::Center)
    .gap(SpaceRole::Xs)
    .pad(SpaceRole::Sm)
    .radius(18.)
    .background(hex(0xFFC966))
    .aria_label(format!("{streak} day streak"))
}

fn progress_ring(picks: u8, p: Palette) -> Component {
    use keel::{
        paint::PaintOp,
        ui::{Alignment, kit::paint_canvas, stack},
    };
    const SEGMENTS: u32 = 144;
    let point = |i: u32| {
        let angle =
            (i as f32 / SEGMENTS as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        let (y, x) = angle.sin_cos();
        (24.5 + 19. * x, 24.5 + 19. * y)
    };
    let ops = (0..SEGMENTS)
        .map(|i| {
            let (x0, y0) = point(i);
            let (x1, y1) = point(i + 1);
            PaintOp::Line {
                x0,
                y0,
                x1,
                y1,
                width: 3.,
                dash: Vec::new(),
                color: if i < u32::from(picks) * SEGMENTS / 3 {
                    AMBER
                } else {
                    p.line
                },
            }
        })
        .collect::<Vec<_>>();
    stack([
        paint_canvas("daily-picks-ring", Vec2::new(49., 49.), signal(ops))
            .build()
            .width(49.)
            .height(49.),
        text(format!("{picks}/3"))
            .text_size(12.)
            .font_weight(800)
            .tabular_numbers(true)
            .color(p.ink)
            .align(Alignment::Center),
    ])
    .width(49.)
    .height(49.)
    .aria_label(format!("{picks} of 3 free daily picks used"))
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
                            Mark::Correct => 0x138253,
                            Mark::Present => 0xECAA29,
                            Mark::Absent => 0x666056,
                        };
                        empty()
                            .width(20.)
                            .height(20.)
                            .radius(4.)
                            .background(hex(color))
                    })
                    .collect::<Vec<_>>(),
            )
            .gap(SpaceRole::Xs)
            .aria_label(description)
        })
        .collect::<Vec<_>>();
    column(rows)
        .gap(SpaceRole::Xs)
        .aria_label("Spoiler-free result pattern")
}

fn state_text(
    journal: &Journal,
    status: &Snapshot,
    day: NaiveDate,
    game: Game,
    l: Locale,
) -> String {
    if let Some((won, millis)) = status
        .completion(day, game)
        .or_else(|| journal.completion(day, game))
    {
        return if won {
            millis.map_or_else(|| "✓".into(), |ms| format!("✓ {}", duration(ms)))
        } else {
            l.t("Played", "已玩", "已玩").into()
        };
    }
    if journal.has_daily(day, game) || status.picked(day, game) || journal.has_practice(day, game) {
        l.t("Resume", "繼續", "继续").into()
    } else {
        l.t("Play", "開始", "开始").into()
    }
}

pub(super) fn duration(ms: u64) -> String {
    let seconds = (ms / 1000).max(1);
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

type Open = Rc<dyn Fn(Game)>;

fn cards(
    editions: impl Iterator<Item = &'static Edition>,
    l: Locale,
    p: Palette,
    label: impl Fn(Game) -> String,
    open: Open,
) -> Component {
    let cards = editions
        .map(|ed| {
            let (title, state) = (shell::game_copy(ed.game, l).0, label(ed.game));
            let activate = open.clone();
            col![
                row![
                    art(ed, 8.),
                    text(state.clone())
                        .text_size(11.)
                        .font_weight(800)
                        .color(INK)
                        .pad(SpaceRole::Xs)
                        .radius(10.)
                        .background(hex(0xFCF7EB))
                ]
                .main_axis(MainAxisAlignment::SpaceBetween)
                .cross_axis(CrossAxisAlignment::Center),
                text(title)
                    .font_family("display")
                    .font_weight(800)
                    .text_size(16.)
                    .color(INK),
                text(ed.line(l)).text_size(11.).color(hex(0x46372B)),
            ]
            .modify_style(|s| s.gap = 5.)
            .pad(SpaceRole::Sm)
            .radius(16.)
            .background(hex(ed.color))
            .min_height(108.)
            .flex(1.)
            .role(SemanticRole::Button)
            .aria_label(format!("{title} · {state}"))
            .on_press(move |_| activate(ed.game))
        })
        .collect::<Vec<_>>();
    let mut iter = cards.into_iter();
    let rows = std::iter::from_fn(|| {
        let first = iter.next()?;
        let second = iter.next().unwrap_or_else(|| empty().flex(1.));
        Some(row![first, second].gap(SpaceRole::Sm))
    })
    .collect::<Vec<_>>();
    column(rows).gap(SpaceRole::Sm).color(p.ink)
}

pub(super) struct Today<'a> {
    pub journal: &'a Journal,
    pub status: &'a Snapshot,
    pub day: NaiveDate,
    pub filter: Signal<Filter, Write>,
    pub current: Filter,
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
    let open = state_text(v.journal, v.status, v.day, ed.game, l);
    let minutes = format!("~{} {}", ed.mins, l.t("min", "分鐘", "分钟"));
    let filters = keel::ui::row(
        Filter::ALL
            .into_iter()
            .map(|f| {
                p.pill(f.label(l), f == v.current)
                    .text_size(12.)
                    .flex(1.)
                    .on_press(move |_| v.filter.set(f))
            })
            .collect::<Vec<_>>(),
    )
    .modify_style(|s| s.gap = 5.);
    col![
        row![
            col![
                text(date_string(v.day, l))
                    .text_size(13.)
                    .font_weight(800)
                    .color(p.muted),
                display(l.t("Today", "今日", "今日"), 37.)
            ],
            row![
                streak_badge(v.status.streak.unwrap_or_default()),
                progress_ring(picks, p)
            ]
            .gap(SpaceRole::Sm)
            .cross_axis(CrossAxisAlignment::Center)
        ]
        .main_axis(MainAxisAlignment::SpaceBetween)
        .cross_axis(CrossAxisAlignment::Center),
        col![
            row![
                text(l.t("Today's Spotlight", "今日焦點", "今日焦点"))
                    .font_weight(800)
                    .text_size(13.)
                    .color(INK),
                text(minutes)
                    .text_size(12.)
                    .font_weight(700)
                    .color(INK)
                    .pad(SpaceRole::Xs)
                    .radius(8.)
                    .background(hex(0xFCF7EB))
            ]
            .main_axis(MainAxisAlignment::SpaceBetween)
            .cross_axis(CrossAxisAlignment::Center),
            row![
                col![
                    display(title, 32.).color(INK),
                    text(ed.line(l)).color(hex(0x46372B)).text_size(13.)
                ]
                .flex(1.),
                art(ed, 18.)
            ]
            .gap(SpaceRole::Sm)
            .cross_axis(CrossAxisAlignment::Center),
            primary(&open)
                .aria_label(format!("{title} · {open} · Spotlight"))
                .on_press(move |_| spot(ed.game)),
        ]
        .gap(SpaceRole::Sm)
        .pad(SpaceRole::Md)
        .radius(22.)
        .background(hex(ed.color)),
        text(l.t(
            "Pick any 3 daily games for free. Starting a new daily uses a pick.",
            "每日免費任選三款，開始新挑戰會使用一次名額。",
            "每日免费任选三款，开始新挑战会使用一次名额。"
        ))
        .text_size(12.)
        .color(p.muted),
        filters,
        display(l.t("The puzzle shelf", "益智遊戲", "益智游戏"), 22.),
        cards(
            EDITIONS
                .iter()
                .filter(|ed| v.current == Filter::All || v.current == ed.filter),
            l,
            p,
            |game| state_text(v.journal, v.status, v.day, game, l),
            v.open
        ),
    ]
    .gap(SpaceRole::Sm)
}

pub(super) fn tabs(
    current: Screen,
    next: Signal<Screen, Write>,
    l: Locale,
    p: Palette,
) -> Component {
    let tabs = [
        (Screen::Today, "▦", l.t("Today", "今日", "今日")),
        (Screen::Archive, "▤", l.t("Archive", "檔案", "档案")),
        (Screen::Stats, "▥", l.t("Stats", "紀錄", "记录")),
    ];
    col![
        empty().height(1.).background(p.line),
        keel::ui::row(
            tabs.into_iter()
                .map(|(key, glyph, label)| {
                    let selected =
                        current == key || (key == Screen::Stats && current == Screen::Account);
                    let ink = if selected { p.ink } else { p.muted };
                    col![
                        text(glyph).font_weight(800).text_size(16.).color(ink),
                        text(label).text_size(11.).font_weight(800).color(ink)
                    ]
                    .cross_axis(CrossAxisAlignment::Center)
                    .main_axis(MainAxisAlignment::Center)
                    .height(50.)
                    .flex(1.)
                    .radius(14.)
                    .background(if selected { p.tray } else { p.paper })
                    .color(if selected { p.ink } else { p.muted })
                    .role(SemanticRole::Button)
                    .aria_label(label)
                    .on_press(move |_| next.set(key))
                })
                .collect::<Vec<_>>()
        )
        .pad(SpaceRole::Xs)
        .gap(SpaceRole::Sm)
    ]
    .background(p.paper)
}

pub(super) struct Archive {
    pub today: NaiveDate,
    pub selection: Signal<Option<NaiveDate>, Write>,
    pub day: Option<NaiveDate>,
    pub open: Open,
    pub plus: Rc<dyn Fn()>,
}

pub(super) fn archive(view: Archive, l: Locale, p: Palette) -> Component {
    let Archive {
        today,
        selection,
        day,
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
            cells.push(empty().flex(1.));
        }
    }
    cells.extend(dates.into_iter().map(|date| {
        let active = day == Some(date);
        p.control(date.day().to_string())
            .text_size(13.)
            .flex(1.)
            .aria_label(date_string(date, l))
            .background(if active { AMBER } else { p.tray })
            .color(if active { INK } else { p.ink })
            .on_press(move |_| selection.set(Some(date)))
    }));
    while cells.len() % 7 != 0 {
        cells.push(empty().flex(1.));
    }
    let mut rows = vec![keel::ui::row(["M", "T", "W", "T", "F", "S", "S"].map(
        |d| {
            text(d)
                .flex(1.)
                .text_align(TextAlign::Center)
                .text_size(11.)
                .color(p.muted)
        },
    ))];
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        rows.push(
            keel::ui::row(cells.by_ref().take(7).collect::<Vec<_>>()).modify_style(|s| s.gap = 4.),
        );
    }
    let plans = primary(l.t("Explore Tryit Plus", "探索 Tryit Plus", "探索 Tryit Plus"))
        .on_press(move |_| plus());
    col![
        display(l.t("Archive", "檔案", "档案"), 37.),
        text(period).font_weight(800).color(p.ink),
        text(l.t(
            "Choose a date to play its practice set.",
            "選擇日期，即可玩當天的練習版。",
            "选择日期，即可玩当天的练习版。"
        ))
        .color(p.muted),
        column(rows).gap(SpaceRole::Xs),
        plans,
        match day {
            Some(date) => col![
                display(date_string(date, l), 23.),
                text(l.t(
                    "Practice editions work offline and don't count toward your daily streak.",
                    "練習版可離線遊玩，不計入每日連勝。",
                    "练习版可离线游玩，不计入每日连胜。"
                ))
                .color(p.muted),
                cards(
                    EDITIONS.iter(),
                    l,
                    p,
                    |_| l.t("Practice", "練習", "练习").into(),
                    open
                )
            ]
            .gap(SpaceRole::Sm),
            None => empty(),
        }
    ]
    .gap(SpaceRole::Md)
}

pub(super) fn preview(game: Game) -> Component {
    EDITIONS
        .iter()
        .find(|ed| ed.game == game)
        .map_or_else(empty, |ed| {
            col![art(ed, 27.)]
                .pad(SpaceRole::Md)
                .radius(20.)
                .background(hex(ed.color))
                .cross_axis(CrossAxisAlignment::Center)
        })
}

pub(super) fn stats(status: &Snapshot, offline_streak: u32, l: Locale, p: Palette) -> Component {
    let records = status.records.as_ref();
    let summary = col![
        text(l.t("DAILY STREAK", "每日連勝", "每日连胜"))
            .font_weight(800)
            .text_size(12.)
            .color(INK),
        row![
            streak_badge(status.streak.unwrap_or_default()),
            text(l.t("days in a row", "日連勝", "天连胜")).color(INK)
        ]
        .cross_axis(CrossAxisAlignment::Center)
        .gap(SpaceRole::Sm),
        text(format!(
            "{} · {offline_streak}",
            l.t("Practice streak", "練習連勝", "练习连胜")
        ))
        .text_size(12.)
        .color(INK),
    ]
    .gap(SpaceRole::Xs)
    .pad(SpaceRole::Md)
    .radius(20.)
    .background(hex(0xF5CB6D));
    let items = records
        .and_then(|r| r["games"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let game = Game::ALL
                .into_iter()
                .find(|g| r["gameSlug"].as_str() == Some(g.slug()))?;
            let best = r["bestScore"].as_u64()?;
            Some(
                row![
                    text(shell::game_copy(game, l).0).font_weight(700),
                    text(best.to_string()).font_weight(800)
                ]
                .main_axis(MainAxisAlignment::SpaceBetween)
                .pad(SpaceRole::Sm)
                .radius(10.)
                .background(p.tray),
            )
        })
        .collect::<Vec<_>>();
    col![
        display(l.t("Stats", "紀錄", "记录"), 37.),
        summary,
        display(l.t("Personal bests", "個人最佳", "个人最佳"), 23.),
        if items.is_empty() {
            text(l.t(
                "Finish a daily puzzle to start your record.",
                "完成每日謎題，開始建立紀錄。",
                "完成每日谜题，开始建立记录。",
            ))
            .color(p.muted)
        } else {
            column(items).gap(SpaceRole::Xs)
        }
    ]
    .gap(SpaceRole::Sm)
}
