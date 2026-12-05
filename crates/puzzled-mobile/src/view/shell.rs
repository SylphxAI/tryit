use super::*;
use crate::native::{Intent, Snapshot};
use commerce::auth::AuthProvider;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Locale {
    #[default]
    En,
    Hk,
    Cn,
}
impl Locale {
    pub fn t(self, en: &'static str, hk: &'static str, cn: &'static str) -> &'static str {
        match self {
            Self::En => en,
            Self::Hk => hk,
            Self::Cn => cn,
        }
    }
    pub fn legal(self, policy: bool) -> String {
        let prefix = self.t("", "/zh-HK", "/zh-CN");
        let path = if policy { "privacy" } else { "terms" };
        format!("https://tryit.fun{prefix}/{path}?embed=app")
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Prefs {
    pub locale: Locale,
    pub theme: Theme,
    pub haptics: bool,
    pub reminders: bool,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            locale: Locale::En,
            theme: Theme::System,
            haptics: true,
            reminders: false,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Screen {
    #[default]
    Today,
    Archive,
    Stats,
    Paywall,
    Account,
    Delete,
    Settings,
}
pub(super) type WorldUi = keel::ui::Binding<keel::World<Service>>;

impl Screen {
    /// The three tab roots; every other screen is pushed above one of them.
    pub fn is_root(self) -> bool {
        matches!(self, Self::Today | Self::Archive | Self::Stats)
    }
}

type Palette = super::editorial::Palette;
use super::editorial::{display, hex};
use super::icons::{Icon, Mark, icon, mark};
use keel::ui::Checked;

/// Everything a secondary screen needs: navigation, state, theme.
pub(super) struct Ctx<'a> {
    pub screen: Signal<Screen, Write>,
    pub back: Rc<dyn Fn()>,
    pub prefs: Signal<Prefs, Write>,
    pub current: Prefs,
    pub snapshot: &'a Snapshot,
    pub world: WorldUi,
    pub email: Signal<String, Write>,
    pub otp: Signal<String, Write>,
    pub plan: Signal<String, Write>,
    pub p: Palette,
}

const PLUS_AMBER: u32 = 0xF4B42A;
const CRIMSON: u32 = 0xC4312E;
const SWITCH_ON: u32 = 0x2FB27A;

fn gap(component: Component, gap: f32) -> Component {
    component.modify_style(move |s| s.gap = gap)
}

fn inset(component: Component, h: f32, v: f32) -> Component {
    component.modify_style(move |s| s.padding = keel::ui::EdgeInsets::symmetric(h, v))
}

fn centre(component: Component) -> Component {
    component
        .main_axis(MainAxisAlignment::Center)
        .cross_axis(CrossAxisAlignment::Center)
}

fn bordered(component: Component, color: Srgba, width: f32) -> Component {
    component.modify_style(move |s| {
        s.border = Some(color.into());
        s.border_width = width;
    })
}

/// The fixed navigation bar above a pushed screen: circular back, centred title.
pub(super) fn bar(title: &str, l: Locale, p: Palette, back: Rc<dyn Fn()>) -> Component {
    let button = centre(col![icon("bar-back", Icon::Back, 22., p.ink)])
        .width(44.)
        .height(44.)
        .radius(22.)
        .background(p.card)
        .role(SemanticRole::Button)
        .aria_label(l.t("Back", "返回", "返回"))
        .on_press(move |_| back());
    col![
        inset(
            row![
                button,
                display(title, 18.)
                    .color(p.ink)
                    .text_align(TextAlign::Center)
                    .flex(1.),
                empty().width(44.),
            ]
            .cross_axis(CrossAxisAlignment::Center),
            12.,
            6.
        ),
        empty().height(1.).background(p.line),
    ]
    .background(p.paper)
}

/// A rounded-square glyph badge, the leading mark of a settings row.
fn badge(id: &str, glyph: Icon, fill: u32) -> Component {
    centre(col![icon(id, glyph, 17., Srgba::WHITE)])
        .width(30.)
        .height(30.)
        .radius(8.)
        .background(hex(fill))
}

fn title_block(p: Palette, title: &str, subtitle: Option<&str>, ink: Srgba) -> Component {
    let mut lines = vec![
        text(title.to_string())
            .text_size(16.)
            .font_weight(600)
            .color(ink),
    ];
    if let Some(subtitle) = subtitle {
        lines.push(text(subtitle.to_string()).text_size(13.).color(p.muted));
    }
    gap(column(lines), 1.).flex(1.)
}

fn chevron(id: &str, p: Palette) -> Component {
    icon(id, Icon::Forward, 15., p.muted)
}

/// One row of a grouped list: badge, title (+ subtitle), trailing accessory.
fn row_of(lead: Component, body: Component, trailing: Component) -> Component {
    inset(
        gap(row![lead, body, trailing], 12.).cross_axis(CrossAxisAlignment::Center),
        16.,
        11.,
    )
    .min_height(56.)
}

/// A tappable list row ending in a chevron.
fn nav_row(
    p: Palette,
    id: &str,
    lead: Component,
    title: &str,
    ink: Srgba,
    press: impl Fn() + 'static,
) -> Component {
    row_of(
        lead,
        title_block(p, title, None, ink),
        chevron(&format!("{id}-chevron"), p),
    )
    .role(SemanticRole::Button)
    .aria_label(title.to_string())
    .on_press(move |_| press())
}

/// iOS-style switch: a 51×31 track with a white 27pt knob.
fn switch_track(on: bool, p: Palette) -> Component {
    let off = if p.dark { hex(0x3A3732) } else { hex(0xDDD7CB) };
    let knob = empty()
        .width(27.)
        .height(27.)
        .radius(13.5)
        .background(Srgba::WHITE)
        .elevation(2.);
    let track = row![knob]
        .width(51.)
        .height(31.)
        .radius(15.5)
        .background(if on { hex(SWITCH_ON) } else { off })
        .cross_axis(CrossAxisAlignment::Center)
        .main_axis(if on {
            MainAxisAlignment::End
        } else {
            MainAxisAlignment::Start
        });
    inset(track, 2., 2.).aria_hidden(true)
}

/// A whole-row switch (`role=switch`), labelled by its title.
fn switch_row(
    p: Palette,
    lead: Component,
    title: &str,
    subtitle: Option<&str>,
    on: bool,
    press: impl Fn() + 'static,
) -> Component {
    row_of(
        lead,
        title_block(p, title, subtitle, p.ink),
        switch_track(on, p),
    )
    .role(SemanticRole::Switch)
    .aria_checked(Checked::from_bool(on))
    .aria_label(title.to_string())
    .on_press(move |_| press())
}

/// A compact segmented control; each segment is a pressed-state button.
type Segment = (String, bool, Rc<dyn Fn()>);

fn segmented(p: Palette, segments: Vec<Segment>) -> Component {
    let selected = if p.dark { hex(0x3F3C36) } else { Srgba::WHITE };
    let items = segments
        .into_iter()
        .map(|(label, active, press)| {
            let cell = centre(col![
                text(label.clone())
                    .text_size(13.)
                    .font_weight(if active { 700 } else { 600 })
                    .color(if active { p.ink } else { p.muted })
                    .max_lines(1)
            ])
            .height(32.)
            .flex(1.)
            .radius(9.)
            .role(SemanticRole::Button)
            .aria_label(label)
            .aria_pressed(Checked::from_bool(active))
            .on_press(move |_| press());
            if active {
                cell.background(selected).elevation(1.)
            } else {
                cell
            }
        })
        .collect::<Vec<_>>();
    inset(gap(keel::ui::row(items), 2.), 2., 2.)
        .radius(11.)
        .background(p.tray)
}

/// A grouped surface: rows separated by hairlines inset past the badge.
fn list(p: Palette, rows: Vec<Component>) -> Component {
    let mut items = Vec::with_capacity(rows.len() * 2);
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            items.push(
                empty()
                    .height(1.)
                    .background(p.line)
                    .margin(keel::ui::EdgeInsets::only(58., 0., 0., 0.)),
            );
        }
        items.push(row);
    }
    column(items).radius(20.).background(p.card).clip(true)
}

fn section(p: Palette, label: &str, body: Component, footer: Option<&str>) -> Component {
    let mut parts = vec![
        text(label.to_string())
            .text_size(12.)
            .font_weight(800)
            .color(p.muted)
            .margin(keel::ui::EdgeInsets::only(16., 0., 0., 0.)),
        body,
    ];
    if let Some(footer) = footer {
        parts.push(
            text(footer.to_string())
                .text_size(12.)
                .color(p.muted)
                .margin(keel::ui::EdgeInsets::only(16., 0., 16., 0.)),
        );
    }
    gap(column(parts), 8.)
}

fn open_plans(world: &WorldUi, screen: Signal<Screen, Write>) -> impl Fn() + 'static {
    let world = world.clone();
    move || {
        world.intent(Service::Native(Intent::Products));
        screen.set(Screen::Paywall);
    }
}

/// Settings: membership, preferences, account, subscription and legal.
pub(super) fn settings(c: &Ctx<'_>) -> Component {
    let (l, p, current, prefs) = (c.current.locale, c.p, c.current, c.prefs);
    let theme = segmented(
        p,
        [
            (l.t("System", "跟隨系統", "跟随系统"), Theme::System),
            (l.t("Light", "淺色", "浅色"), Theme::Light),
            (l.t("Dark", "深色", "深色"), Theme::Dark),
        ]
        .into_iter()
        .map(|(label, theme)| {
            let press: Rc<dyn Fn()> = Rc::new(move || prefs.update(|p| p.theme = theme));
            (label.to_string(), current.theme == theme, press)
        })
        .collect(),
    );
    let language = segmented(
        p,
        [
            (Locale::En, "English"),
            (Locale::Hk, "繁體中文"),
            (Locale::Cn, "简体中文"),
        ]
        .into_iter()
        .map(|(locale, label)| {
            let press: Rc<dyn Fn()> = Rc::new(move || prefs.update(|p| p.locale = locale));
            (label.to_string(), current.locale == locale, press)
        })
        .collect(),
    );
    let stacked = |id: &str, glyph: Icon, fill: u32, title: &str, control: Component| {
        gap(
            col![
                gap(
                    row![badge(id, glyph, fill), title_block(p, title, None, p.ink)],
                    12.
                )
                .cross_axis(CrossAxisAlignment::Center),
                control,
            ],
            12.,
        )
        .modify_style(|s| s.padding = keel::ui::EdgeInsets::only(16., 12., 16., 14.))
    };
    let reminders = c.world.clone();
    let reminders_on = current.reminders;
    let preferences = list(
        p,
        vec![
            stacked(
                "pref-appearance",
                Icon::Appearance,
                0x5B5BD6,
                l.t("Appearance", "外觀", "外观"),
                theme,
            ),
            stacked(
                "pref-language",
                Icon::Globe,
                0x2F7DE1,
                l.t("Language", "語言", "语言"),
                language,
            ),
            switch_row(
                p,
                badge("pref-haptics", Icon::Haptics, 0xE0641C),
                l.t("Haptics", "觸感回饋", "触感反馈"),
                None,
                current.haptics,
                move || prefs.update(|p| p.haptics = !p.haptics),
            ),
            switch_row(
                p,
                badge("pref-reminders", Icon::Bell, 0xE5484D),
                l.t("Daily reminders", "每日提示", "每日提醒"),
                Some(l.t(
                    "7:00 PM local time",
                    "本地時間晚上 7:00",
                    "当地时间晚上 7:00",
                )),
                reminders_on,
                move || reminders.intent(Service::Native(Intent::Reminder(!reminders_on))),
            ),
        ],
    );
    let link_row = |id: &'static str, glyph: Icon, fill: u32, title: &str, url: String| {
        let world = c.world.clone();
        nav_row(p, id, badge(id, glyph, fill), title, p.ink, move || {
            world.intent(Service::Link(url.clone()))
        })
    };
    let legal = list(
        p,
        vec![
            link_row(
                "legal-manage",
                Icon::Card,
                0x2FB27A,
                l.t("Manage Subscription", "管理訂閱", "管理订阅"),
                store_management(),
            ),
            link_row(
                "legal-privacy",
                Icon::Shield,
                0x6E6A60,
                l.t("Privacy Policy", "私隱政策", "隐私政策"),
                l.legal(true),
            ),
            link_row(
                "legal-terms",
                Icon::Document,
                0x6E6A60,
                l.t("Terms of Service", "服務條款", "服务条款"),
                l.legal(false),
            ),
        ],
    );
    gap(
        col![
            plus_card(c),
            section(
                p,
                l.t("PREFERENCES", "偏好設定", "偏好设置"),
                preferences,
                None
            ),
            section(
                p,
                l.t("ACCOUNT", "帳戶", "账户"),
                account_card(c),
                Some(l.t(
                    "Practice progress always stays on this device.",
                    "練習進度只會儲存在這部裝置。",
                    "练习进度只会保存在此设备。",
                ))
            ),
            section(
                p,
                l.t("SUBSCRIPTION & LEGAL", "訂閱及法律", "订阅与法律"),
                legal,
                None
            ),
        ],
        24.,
    )
}

/// The Tryit Plus membership card: value framing, or active status.
fn plus_card(c: &Ctx<'_>) -> Component {
    let (l, entitled) = (c.current.locale, c.snapshot.entitled);
    let crown = centre(col![icon("plus-crown", Icon::Crown, 22., hex(PLUS_AMBER))])
        .width(44.)
        .height(44.)
        .radius(22.)
        .background(INK);
    let subtitle = if entitled {
        l.t(
            "Every daily puzzle unlocked",
            "已解鎖所有每日謎題",
            "已解锁全部每日谜题",
        )
    } else {
        l.t(
            "Unlock all 19 daily puzzles & the full archive",
            "解鎖全部 19 款每日謎題及完整檔案",
            "解锁全部 19 款每日谜题及完整档案",
        )
    };
    let trailing = if entitled {
        gap(
            row![
                icon("plus-active", Icon::Check, 14., hex(0x0F6B43)),
                text(l.t("Active", "已啟用", "已启用"))
                    .text_size(13.)
                    .font_weight(800)
                    .color(hex(0x0F6B43)),
            ],
            4.,
        )
        .cross_axis(CrossAxisAlignment::Center)
        .height(30.)
        .radius(15.)
        .background(Srgba::WHITE.with_alpha(0.7))
        .modify_style(|s| s.padding = keel::ui::EdgeInsets::symmetric(10., 0.))
    } else {
        gap(
            row![
                text(l.t("View plans", "查看方案", "查看方案"))
                    .text_size(13.)
                    .font_weight(800)
                    .color(hex(0xF7F4EE)),
                icon("plus-go", Icon::Forward, 13., hex(0xF7F4EE)),
            ],
            2.,
        )
        .cross_axis(CrossAxisAlignment::Center)
        .height(32.)
        .radius(16.)
        .background(INK)
        .modify_style(|s| s.padding = keel::ui::EdgeInsets::only(12., 0., 8., 0.))
    };
    let open = open_plans(&c.world, c.screen);
    gap(
        row![
            crown,
            gap(
                col![
                    display("Tryit Plus", 19.).color(INK),
                    text(subtitle).text_size(13.).color(INK.with_alpha(0.78)),
                ],
                2.
            )
            .flex(1.),
            trailing,
        ],
        12.,
    )
    .cross_axis(CrossAxisAlignment::Center)
    .pad(SpaceRole::Md)
    .radius(22.)
    .background(hex(PLUS_AMBER))
    .role(SemanticRole::Button)
    .aria_label(if entitled {
        l.t(
            "Tryit Plus · Active",
            "Tryit Plus · 已啟用",
            "Tryit Plus · 已启用",
        )
    } else {
        l.t("Explore Tryit Plus", "探索 Tryit Plus", "探索 Tryit Plus")
    })
    .on_press(move |_| open())
}

/// A full-width 50pt button with an optional leading mark.
fn wide(label: &str, lead: Option<Component>, fill: Srgba, ink: Srgba) -> Component {
    let mut parts = Vec::new();
    if let Some(lead) = lead {
        parts.push(lead);
    }
    parts.push(
        text(label.to_string())
            .text_size(17.)
            .font_weight(600)
            .color(ink),
    );
    centre(gap(keel::ui::row(parts), 8.))
        .height(50.)
        .radius(12.)
        .background(fill)
        .role(SemanticRole::Button)
        .aria_label(label.to_string())
}

fn input(
    id: &str,
    label: &str,
    placeholder: &str,
    value: Signal<String, Write>,
    kind: keel::ui::InputType,
    hint: keel::ui::TextContentHint,
    p: Palette,
) -> Component {
    let field = keel::ui::kit::text_field_with_content_hint(
        id,
        value,
        keel::ui::kit::TextFieldProps {
            label: label.into(),
            label_placement: keel::ui::kit::LabelPlacement::Hidden,
            placeholder: placeholder.into(),
            input_type: kind,
            ..Default::default()
        },
        hint,
    );
    let _ = p;
    col![field]
}

fn primary_action(label: &str, aria: String, press: impl Fn() + 'static) -> Component {
    wide(label, None, hex(PLUS_AMBER), INK)
        .modify_style(|s| s.font_weight = 800)
        .aria_label(aria)
        .on_press(move |_| press())
}

/// The account card: provider sign-in, email code, or the signed-in profile.
fn account_card(c: &Ctx<'_>) -> Component {
    let (l, p, snapshot) = (c.current.locale, c.p, c.snapshot);
    let header = row_of(
        centre(col![icon("account-sync", Icon::Sync, 20., p.accent_text)])
            .width(40.)
            .height(40.)
            .radius(20.)
            .background(hex(PLUS_AMBER).with_alpha(0.22)),
        title_block(
            p,
            l.t(
                "Sync streaks across devices",
                "跨裝置同步連勝",
                "跨设备同步连胜",
            ),
            Some(l.t(
                "Sign in to keep your daily streak safe.",
                "登入即可保留你的每日連勝。",
                "登录即可保留你的每日连胜。",
            )),
            p.ink,
        ),
        empty(),
    );
    if snapshot.signed_in {
        return signed_in(c);
    }
    let mut body = vec![header];
    if !snapshot.available {
        body.push(
            text(l.t(
                "Sign-in is unavailable right now. You can keep playing.",
                "暫時無法登入，你仍然可以玩。",
                "暂时无法登录，你仍然可以玩。",
            ))
            .text_size(14.)
            .color(p.muted)
            .margin(keel::ui::EdgeInsets::only(16., 0., 16., 16.)),
        );
        return column(body).radius(20.).background(p.card);
    }
    // Sign in with Apple HIG: black on light, white on dark.
    let (apple_fill, apple_ink) = if p.dark {
        (Srgba::WHITE, Srgba::BLACK)
    } else {
        (Srgba::BLACK, Srgba::WHITE)
    };
    let world = c.world.clone();
    let apple = wide(
        l.t("Continue with Apple", "使用 Apple 繼續", "使用 Apple 继续"),
        Some(mark("mark-apple", Mark::Apple, 19., apple_ink)),
        apple_fill,
        apple_ink,
    )
    .on_press(move |_| world.intent(Service::Native(Intent::SignIn(AuthProvider::Apple))));
    let world = c.world.clone();
    let google = bordered(
        wide(
            l.t(
                "Continue with Google",
                "使用 Google 繼續",
                "使用 Google 继续",
            ),
            Some(mark("mark-google", Mark::Google, 18., p.ink)),
            if p.dark { hex(0x131314) } else { Srgba::WHITE },
            p.ink,
        ),
        if p.dark { hex(0x8E918F) } else { hex(0xD6D0C4) },
        1.,
    )
    .on_press(move |_| world.intent(Service::Native(Intent::SignIn(AuthProvider::Google))));
    let providers = if cfg!(target_os = "android") {
        vec![google, apple]
    } else {
        vec![apple, google]
    };
    let rule = || empty().height(1.).flex(1.).background(p.line);
    let divider = gap(
        row![
            rule(),
            text(l.t(
                "or continue with email",
                "或使用電郵繼續",
                "或使用电子邮件继续"
            ))
            .text_size(12.)
            .font_weight(600)
            .color(p.muted),
            rule(),
        ],
        10.,
    )
    .cross_axis(CrossAxisAlignment::Center);
    let email = c.email;
    let mut form = providers;
    form.push(divider);
    form.push(input(
        "account-email",
        l.t("Email address", "電郵地址", "电子邮件地址"),
        "name@example.com",
        email,
        keel::ui::InputType::Email,
        keel::ui::TextContentHint::Email,
        p,
    ));
    let send = c.world.clone();
    let send_code = move || send.intent(Service::Native(Intent::Email(email.get())));
    if snapshot.flow {
        form.push(otp_card(c));
        form.push(
            centre(col![
                text(l.t("Resend code", "重新發送驗證碼", "重新发送验证码"))
                    .text_size(14.)
                    .font_weight(700)
                    .color(p.accent_text)
            ])
            .height(44.)
            .role(SemanticRole::Button)
            .aria_label(l.t("Resend code", "重新發送驗證碼", "重新发送验证码"))
            .on_press(move |_| send_code()),
        );
    } else {
        let label = l.t("Send code", "發送驗證碼", "发送验证码");
        form.push(primary_action(label, label.into(), send_code));
    }
    body.push(
        gap(column(form), 12.)
            .modify_style(|s| s.padding = keel::ui::EdgeInsets::only(16., 4., 16., 16.)),
    );
    column(body).radius(20.).background(p.card)
}

fn otp_card(c: &Ctx<'_>) -> Component {
    let (l, p, otp) = (c.current.locale, c.p, c.otp);
    let verify = c.world.clone();
    let note = l.t(
        "Enter the 6-digit code we just emailed you.",
        "輸入我們剛電郵給你的六位數驗證碼。",
        "输入我们刚发送到你邮箱的六位数验证码。",
    );
    let label = l.t("Verify code", "確認驗證碼", "验证验证码");
    gap(
        col![
            gap(
                row![
                    icon("otp-mail", Icon::Mail, 18., p.accent_text),
                    text(l.t("Check your inbox", "請查看收件匣", "请查看收件箱"))
                        .text_size(15.)
                        .font_weight(700)
                        .color(p.ink),
                ],
                8.
            )
            .cross_axis(CrossAxisAlignment::Center),
            text(note).text_size(13.).color(p.muted),
            input(
                "account-otp",
                l.t("Six-digit code", "六位數驗證碼", "六位数验证码"),
                "123456",
                otp,
                keel::ui::InputType::Number,
                keel::ui::TextContentHint::OneTimeCode,
                p,
            ),
            primary_action(label, label.into(), move || {
                verify.intent(Service::Native(Intent::Otp(otp.get())))
            }),
        ],
        10.,
    )
    .pad(SpaceRole::Md)
    .radius(16.)
    .background(p.tray)
}

fn signed_in(c: &Ctx<'_>) -> Component {
    let (l, p, screen) = (c.current.locale, c.p, c.screen);
    let avatar = centre(col![icon("profile-avatar", Icon::Person, 22., INK)])
        .width(44.)
        .height(44.)
        .radius(22.)
        .background(hex(PLUS_AMBER));
    let profile = row_of(
        avatar,
        title_block(
            p,
            l.t("Signed in", "已登入", "已登录"),
            Some(l.t(
                "Daily streaks sync across your devices",
                "每日連勝會在你的裝置間同步",
                "每日连胜会在你的设备间同步",
            )),
            p.ink,
        ),
        icon("profile-check", Icon::Check, 18., p.success),
    )
    .aria_label(l.t("Signed in", "已登入", "已登录"));
    let adopt = c.world.clone();
    list(
        p,
        vec![
            profile,
            nav_row(
                p,
                "account-adopt",
                badge("account-adopt", Icon::Sync, 0x2F7DE1),
                l.t("Sync guest progress", "同步訪客進度", "同步访客进度"),
                p.ink,
                move || adopt.intent(Service::Native(Intent::RetryAdopt)),
            ),
            nav_row(
                p,
                "account-delete",
                badge("account-delete", Icon::Trash, CRIMSON),
                l.t("Delete Account", "刪除帳戶", "删除账户"),
                if p.dark { hex(0xFF6B66) } else { hex(CRIMSON) },
                move || screen.set(Screen::Delete),
            ),
        ],
    )
}

/// The dedicated Account screen (reached from a win sheet or the paywall).
pub(super) fn account(c: &Ctx<'_>) -> Component {
    let l = c.current.locale;
    gap(
        col![
            account_card(c),
            text(l.t(
                "Practice progress always stays on this device.",
                "練習進度只會儲存在這部裝置。",
                "练习进度只会保存在此设备。",
            ))
            .text_size(12.)
            .color(c.p.muted)
            .margin(keel::ui::EdgeInsets::only(16., 0., 16., 0.)),
        ],
        8.,
    )
}

fn store_management() -> String {
    if cfg!(target_os = "android") {
        "https://play.google.com/store/account/subscriptions?package=fun.tryit.app".into()
    } else {
        "https://apps.apple.com/account/subscriptions".into()
    }
}

/// A quiet inline text link.
fn text_link(world: &WorldUi, label: &str, url: String, p: Palette) -> Component {
    let world = world.clone();
    centre(col![
        text(label.to_string())
            .text_size(13.)
            .font_weight(700)
            .color(p.accent_text)
    ])
    .height(44.)
    .role(SemanticRole::Link)
    .aria_label(label.to_string())
    .on_press(move |_| world.intent(Service::Link(url.clone())))
}

fn legal_links(c: &Ctx<'_>) -> Component {
    let (l, p) = (c.current.locale, c.p);
    gap(
        row![
            text_link(
                &c.world,
                l.t("Privacy Policy", "私隱政策", "隐私政策"),
                l.legal(true),
                p
            ),
            text("·").text_size(13.).color(p.muted),
            text_link(
                &c.world,
                l.t("Terms of Service", "服務條款", "服务条款"),
                l.legal(false),
                p
            ),
        ],
        8.,
    )
    .cross_axis(CrossAxisAlignment::Center)
    .main_axis(MainAxisAlignment::Center)
}

pub(super) fn delete(c: &Ctx<'_>) -> Component {
    let (l, p, snapshot) = (c.current.locale, c.p, c.snapshot);
    let warning = centre(col![icon(
        "delete-warning",
        Icon::Warning,
        30.,
        hex(CRIMSON)
    )])
    .width(64.)
    .height(64.)
    .radius(32.)
    .background(hex(CRIMSON).with_alpha(if p.dark { 0.28 } else { 0.12 }));
    let fact = |id: &str, glyph: Icon, title: &str, detail: &str| {
        row_of(
            badge(id, glyph, 0x6E6A60),
            title_block(p, title, Some(detail), p.ink),
            empty(),
        )
    };
    let manage = c.world.clone();
    let facts = list(
        p,
        vec![
            fact(
                "delete-erase",
                Icon::Trash,
                l.t("Erased for good", "永久刪除", "永久删除"),
                l.t(
                    "Your Tryit account, saved games and streaks. This can't be undone.",
                    "你的 Tryit 帳戶、已儲存的遊戲及連勝紀錄。此操作無法復原。",
                    "你的 Tryit 账户、已保存的游戏和连胜记录。此操作无法撤销。",
                ),
            ),
            fact(
                "delete-billing",
                Icon::Card,
                l.t("Billing is separate", "收費另外處理", "收费另行处理"),
                l.t(
                    "Deleting Tryit does not cancel Apple or Google billing. Cancel it in your store first.",
                    "刪除 Tryit 不會取消 Apple 或 Google 的收費。請先到商店取消訂閱。",
                    "删除 Tryit 不会取消 Apple 或 Google 的收费。请先到商店取消订阅。",
                ),
            ),
            nav_row(
                p,
                "delete-manage",
                badge("delete-manage", Icon::Card, 0x2FB27A),
                l.t("Manage Subscription", "管理訂閱", "管理订阅"),
                p.ink,
                move || manage.intent(Service::Link(store_management())),
            ),
        ],
    );
    let mut parts = vec![
        gap(
            col![
                warning,
                display(
                    l.t("Delete your account?", "刪除你的帳戶？", "删除你的账户？"),
                    26.
                )
                .color(p.ink)
                .text_align(TextAlign::Center),
            ],
            14.,
        )
        .cross_axis(CrossAxisAlignment::Center)
        .margin(keel::ui::EdgeInsets::only(0., 12., 0., 4.)),
        facts,
    ];
    if snapshot.signed_in && !snapshot.busy {
        let delete = c.world.clone();
        let label = l.t(
            "Permanently delete my account",
            "永久刪除我的帳戶",
            "永久删除我的账户",
        );
        parts.push(
            wide(label, None, hex(CRIMSON), Srgba::WHITE)
                .on_press(move |_| delete.intent(Service::Native(Intent::Delete))),
        );
    } else if snapshot.busy {
        parts.push(
            text(l.t("Deleting…", "正在刪除…", "正在删除…"))
                .text_size(15.)
                .font_weight(700)
                .color(p.muted)
                .text_align(TextAlign::Center)
                .role(SemanticRole::Status),
        );
    }
    let back = c.back.clone();
    parts.push(wide(l.t("Cancel", "取消", "取消"), None, p.tray, p.ink).on_press(move |_| back()));
    gap(column(parts), 16.)
}

struct Plan {
    sku: &'static str,
    title: (&'static str, &'static str, &'static str),
    detail: (&'static str, &'static str, &'static str),
    best: bool,
}

const PLANS: [Plan; 5] = [
    Plan {
        sku: "tryit_plus_annual",
        title: ("Plus · Annual", "Plus · 年費", "Plus · 年费"),
        detail: ("Billed yearly", "每年收費", "按年收费"),
        best: true,
    },
    Plan {
        sku: "tryit_plus_monthly",
        title: ("Plus · Monthly", "Plus · 月費", "Plus · 月费"),
        detail: ("Billed monthly", "每月收費", "按月收费"),
        best: false,
    },
    Plan {
        sku: "tryit_family_annual",
        title: ("Family · Annual", "家庭 · 年費", "家庭 · 年费"),
        detail: (
            "Share with your family · yearly",
            "與家人共享 · 每年收費",
            "与家人共享 · 按年收费",
        ),
        best: false,
    },
    Plan {
        sku: "tryit_family_monthly",
        title: ("Family · Monthly", "家庭 · 月費", "家庭 · 月费"),
        detail: (
            "Share with your family · monthly",
            "與家人共享 · 每月收費",
            "与家人共享 · 按月收费",
        ),
        best: false,
    },
    Plan {
        sku: "tryit_3day_pass",
        title: ("3-Day Pass", "3 日通行證", "3 日通行证"),
        detail: (
            "72 hours of Plus · doesn't renew",
            "72 小時 Plus · 不會續期",
            "72 小时 Plus · 不会续订",
        ),
        best: false,
    },
];

fn plan_card(
    p: Palette,
    l: Locale,
    plan: &Plan,
    price: &str,
    selected: bool,
    choose: Signal<String, Write>,
) -> Component {
    let title = l.t(plan.title.0, plan.title.1, plan.title.2);
    let radio = if selected {
        centre(col![icon(
            &format!("radio-{}", plan.sku),
            Icon::Check,
            14.,
            p.paper
        )])
        .width(24.)
        .height(24.)
        .radius(12.)
        .background(p.ink)
    } else {
        bordered(empty().width(24.).height(24.).radius(12.), p.muted, 1.5)
    };
    let mut heading = vec![text(title).text_size(16.).font_weight(700).color(p.ink)];
    if plan.best {
        heading.push(
            text(l.t("BEST VALUE", "最划算", "最划算"))
                .text_size(10.)
                .font_weight(800)
                .color(INK)
                .radius(8.)
                .background(hex(PLUS_AMBER))
                .modify_style(|s| s.padding = keel::ui::EdgeInsets::symmetric(7., 3.)),
        );
    }
    let sku = plan.sku;
    let card = gap(
        row![
            radio,
            gap(
                col![
                    gap(keel::ui::row(heading), 8.).cross_axis(CrossAxisAlignment::Center),
                    text(l.t(plan.detail.0, plan.detail.1, plan.detail.2))
                        .text_size(13.)
                        .color(p.muted),
                ],
                2.
            )
            .flex(1.),
            text(price.to_string())
                .text_size(16.)
                .font_weight(800)
                .tabular_numbers(true)
                .color(p.ink),
        ],
        12.,
    )
    .cross_axis(CrossAxisAlignment::Center)
    .pad(SpaceRole::Md)
    .min_height(68.)
    .radius(18.)
    .background(p.card)
    .role(SemanticRole::Button)
    .aria_label(format!("{title} · {price}"))
    .aria_pressed(Checked::from_bool(selected))
    .on_press(move |_| choose.set(sku.to_string()));
    if selected {
        bordered(card, p.ink, 2.)
    } else {
        bordered(card, p.line, 1.)
    }
}

/// The paywall: a scrolling value story and plan list, plus the pinned
/// purchase footer (CTA and Restore) that stays above the fold.
pub(super) fn paywall(c: &Ctx<'_>) -> (Component, Component) {
    let (l, p, snapshot, screen) = (c.current.locale, c.p, c.snapshot, c.screen);
    let benefit = |id: &str, label: &str| {
        gap(
            row![
                centre(col![icon(id, Icon::Check, 13., Srgba::WHITE)])
                    .width(22.)
                    .height(22.)
                    .radius(11.)
                    .background(hex(0x17834F)),
                text(label.to_string())
                    .text_size(15.)
                    .font_weight(600)
                    .color(p.ink)
                    .flex(1.),
            ],
            12.,
        )
        .cross_axis(CrossAxisAlignment::Center)
    };
    let hero = gap(
        col![
            centre(col![icon("paywall-crown", Icon::Crown, 30., INK)])
                .width(64.)
                .height(64.)
                .radius(32.)
                .background(hex(PLUS_AMBER)),
            display(
                l.t(
                    "Every daily, every day",
                    "每日謎題，天天全開",
                    "每日谜题，天天全开"
                ),
                28.
            )
            .color(p.ink)
            .text_align(TextAlign::Center),
            text(l.t(
                "Tryit Plus opens the whole puzzle desk.",
                "Tryit Plus 為你打開全部謎題。",
                "Tryit Plus 为你打开全部谜题。",
            ))
            .text_size(15.)
            .color(p.muted)
            .text_align(TextAlign::Center),
        ],
        10.,
    )
    .cross_axis(CrossAxisAlignment::Center)
    .margin(keel::ui::EdgeInsets::only(0., 8., 0., 0.));
    let benefits = gap(
        col![
            benefit(
                "benefit-dailies",
                l.t(
                    "All 19 daily puzzles",
                    "全部 19 款每日謎題",
                    "全部 19 款每日谜题"
                )
            ),
            benefit(
                "benefit-archive",
                l.t("The full puzzle archive", "完整謎題檔案", "完整谜题档案")
            ),
            benefit("benefit-ads", l.t("No ads, ever", "永不賣廣告", "永无广告")),
        ],
        14.,
    )
    .pad(SpaceRole::Md)
    .radius(20.)
    .background(p.card);
    let mut parts = vec![hero, benefits];
    if snapshot.entitled {
        parts.push(
            gap(
                row![
                    icon("paywall-active", Icon::Check, 18., p.success),
                    text(l.t(
                        "Tryit Plus is active on this account.",
                        "此帳戶的 Tryit Plus 已啟用。",
                        "此账户的 Tryit Plus 已启用。",
                    ))
                    .text_size(14.)
                    .font_weight(700)
                    .color(p.success)
                    .flex(1.),
                ],
                10.,
            )
            .cross_axis(CrossAxisAlignment::Center)
            .pad(SpaceRole::Md)
            .radius(16.)
            .background(p.success.with_alpha(0.12))
            .role(SemanticRole::Status),
        );
    }
    let priced = PLANS
        .iter()
        .filter_map(|plan| {
            snapshot
                .prices
                .iter()
                .find(|(id, _)| id == plan.sku)
                .map(|(_, price)| (plan, price.clone()))
        })
        .collect::<Vec<_>>();
    let chosen = c.plan.get();
    let selected = priced
        .iter()
        .find(|(plan, _)| plan.sku == chosen)
        .or_else(|| priced.first())
        .map(|(plan, price)| {
            (
                plan.sku,
                l.t(plan.title.0, plan.title.1, plan.title.2),
                price.clone(),
            )
        });
    if priced.is_empty() {
        let retry = c.world.clone();
        parts.push(
            gap(
                col![
                    text(l.t("Loading plans…", "正在載入方案…", "正在加载方案…"))
                        .text_size(15.)
                        .font_weight(700)
                        .color(p.muted)
                        .role(SemanticRole::Status),
                    centre(col![
                        text(l.t("Load store prices", "讀取商店價格", "读取商店价格"))
                            .text_size(14.)
                            .font_weight(700)
                            .color(p.accent_text)
                    ])
                    .height(44.)
                    .role(SemanticRole::Button)
                    .aria_label(l.t("Load store prices", "讀取商店價格", "读取商店价格"))
                    .on_press(move |_| retry.intent(Service::Native(Intent::Products))),
                ],
                4.,
            )
            .cross_axis(CrossAxisAlignment::Center)
            .pad(SpaceRole::Md)
            .radius(20.)
            .background(p.card),
        );
    } else {
        parts.push(section(
            p,
            l.t("CHOOSE A PLAN", "選擇方案", "选择方案"),
            gap(
                column(
                    priced
                        .iter()
                        .map(|(plan, price)| {
                            plan_card(
                                p,
                                l,
                                plan,
                                price,
                                selected.as_ref().is_some_and(|s| s.0 == plan.sku),
                                c.plan,
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
                10.,
            ),
            None,
        ));
    }
    let mut actions = Vec::new();
    if !snapshot.signed_in {
        actions.push(primary_action(
            l.t(
                "Sign in to buy or restore",
                "登入後購買或還原",
                "登录后购买或恢复",
            ),
            l.t(
                "Sign in to buy or restore",
                "登入後購買或還原",
                "登录后购买或恢复",
            )
            .into(),
            move || screen.set(Screen::Account),
        ));
    } else {
        if let Some((sku, title, price)) = selected {
            let buy = c.world.clone();
            actions.push(primary_action(
                l.t("Continue", "繼續", "继续"),
                format!("{} · {title} · {price}", l.t("Continue", "繼續", "继续")),
                move || buy.intent(Service::Native(Intent::Purchase(sku.into()))),
            ));
        }
        let restore = c.world.clone();
        actions.push(
            centre(col![
                text(l.t("Restore Purchases", "還原購買項目", "恢复购买"))
                    .text_size(14.)
                    .font_weight(700)
                    .color(p.accent_text)
            ])
            .height(44.)
            .role(SemanticRole::Button)
            .aria_label(l.t("Restore Purchases", "還原購買項目", "恢复购买"))
            .on_press(move |_| restore.intent(Service::Native(Intent::Restore))),
        );
    }
    parts.push(
        text(l.t(
            "Monthly and annual plans renew automatically unless cancelled in your store at least 24 hours before the period ends. The 3-Day Pass ends after 72 hours and does not renew. Family plans include store family sharing (Apple Family SKUs only).",
            "月費及年費方案會自動續期，除非你在期滿前最少 24 小時於商店取消。3 日通行證於 72 小時後到期，不會續期。家庭方案附商店家庭共享功能（Apple 僅限家庭方案）。",
            "月费及年费方案会自动续订，除非你在到期前至少 24 小时于商店取消。3 日通行证 72 小时后到期，不会续订。家庭方案包含商店家庭共享功能（Apple 仅限家庭方案）。",
        ))
        .text_size(11.)
        .color(p.muted)
        .text_align(TextAlign::Center)
        .margin(keel::ui::EdgeInsets::only(8., 0., 8., 0.)),
    );
    parts.push(legal_links(c));
    // A flex row fills the screen width; the column then stretches its CTAs.
    let footer = col![
        row![empty().height(1.).flex(1.).background(p.line)],
        row![
            gap(column(actions), 4.)
                .cross_axis(CrossAxisAlignment::Stretch)
                .flex(1.)
        ]
        .modify_style(|s| s.padding = keel::ui::EdgeInsets::only(16., 12., 16., 4.)),
    ]
    .background(p.paper);
    (gap(column(parts), 16.), footer)
}

pub(super) fn game_copy(game: Game, l: Locale) -> (&'static str, &'static str) {
    use Game::*;
    if l == Locale::En {
        return (game.title(), game.rule());
    }
    match game {
        Five => (
            l.t("", "五字猜詞", "五字猜词"),
            l.t(
                "",
                "猜出由五個英文字母組成的單詞。",
                "猜出由五个英文字母组成的单词。",
            ),
        ),
        WordGroups => (
            l.t("", "詞語分組", "词语分组"),
            l.t(
                "",
                "將相關詞語分成四組，每組四個。",
                "将相关词语分成四组，每组四个。",
            ),
        ),
        WordHive => (
            l.t("", "蜂巢拼字", "蜂巢拼字"),
            l.t(
                "",
                "用蜂巢字母拼字，每個詞必須包含中央字母。",
                "用蜂巢字母拼字，每个词必须包含中央字母。",
            ),
        ),
        Crossword => (
            l.t("", "填字遊戲", "填字游戏"),
            l.t(
                "",
                "按提示填入橫向和直向的單詞。",
                "按提示填入横向和纵向的单词。",
            ),
        ),
        Sudoku => (
            l.t("", "數獨", "数独"),
            l.t(
                "",
                "每行、每列及每個九宮格內，數字只可出現一次。",
                "每行、每列及每个九宫格内，数字只能出现一次。",
            ),
        ),
        Nonogram => (
            l.t("", "數繪", "数绘"),
            l.t(
                "",
                "依照數字提示，填黑每行和每列連續的格子。",
                "按照数字提示，涂黑每行和每列连续的格子。",
            ),
        ),
        WordLadder => (
            l.t("", "字梯", "字梯"),
            l.t(
                "",
                "每步只換一個字母，直到拼出目標單詞。",
                "每步只换一个字母，直到拼出目标单词。",
            ),
        ),
        Arithmo => (
            l.t("", "猜算式", "猜算式"),
            l.t(
                "",
                "找出由八個字符組成的正確算式。",
                "找出由八个字符组成的正确算式。",
            ),
        ),
        PatternMatch => (
            l.t("", "圖案配對", "图案配对"),
            l.t(
                "",
                "選三張卡；每項特徵須完全相同或完全不同。",
                "选三张卡；每项特征须完全相同或完全不同。",
            ),
        ),
        BlockSlide => (
            l.t("", "滑塊", "滑块"),
            l.t("", "把有標記的方塊滑向出口。", "把有标记的方块滑向出口。"),
        ),
        Crowns => (
            l.t("", "皇冠", "皇冠"),
            l.t(
                "",
                "每行、每列及每區各放一頂皇冠，皇冠不可相鄰。",
                "每行、每列及每区各放一顶皇冠，皇冠不可相邻。",
            ),
        ),
        Duo => (
            l.t("", "日月", "日月"),
            l.t(
                "",
                "每行每列的太陽和月亮數量相同，不可連續三個相同。",
                "每行每列的太阳和月亮数量相同，不可连续三个相同。",
            ),
        ),
        WordBox => (
            l.t("", "字母盒", "字母盒"),
            l.t(
                "",
                "將單詞首尾相接，連續兩個字母不可來自同一邊。",
                "将单词首尾相接，连续两个字母不可来自同一边。",
            ),
        ),
        QuadWords => (
            l.t("", "四重猜詞", "四重猜词"),
            l.t(
                "",
                "每次猜詞同時填入四個盤面；九次內解開四組。",
                "每次猜词同时填入四个盘面；九次内解开四组。",
            ),
        ),
        KillerSudoku => (
            l.t("", "殺手數獨", "杀手数独"),
            l.t(
                "",
                "同一籠內數字不可重複，總和須等於提示數。",
                "同一笼内数字不可重复，总和须等于提示数。",
            ),
        ),
        Cryptogram => (
            l.t("", "密碼字謎", "密码字谜"),
            l.t("", "替換密碼字母，還原原句。", "替换密码字母，还原原句。"),
        ),
        WordSearch => (
            l.t("", "尋字", "寻字"),
            l.t(
                "",
                "點選單詞的兩端，在字母方格內找出所有單詞。",
                "点选单词的两端，在字母方格内找出所有单词。",
            ),
        ),
        NumberPath => (
            l.t("", "數字路徑", "数字路径"),
            l.t(
                "",
                "連成一條路徑經過所有方格，並按順序走過數字。",
                "连成一条路径经过所有方格，并按顺序走过数字。",
            ),
        ),
        PipPlace => (
            l.t("", "多米諾點數", "多米诺点数"),
            l.t(
                "",
                "用骨牌填滿棋盤，符合每個區域的點數條件。",
                "用骨牌填满棋盘，符合每个区域的点数条件。",
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legal_destinations_are_embedded_for_all_three_locales() {
        for (locale, prefix) in [
            (Locale::En, ""),
            (Locale::Hk, "/zh-HK"),
            (Locale::Cn, "/zh-CN"),
        ] {
            assert_eq!(
                locale.legal(true),
                format!("https://tryit.fun{prefix}/privacy?embed=app")
            );
            assert_eq!(
                locale.legal(false),
                format!("https://tryit.fun{prefix}/terms?embed=app")
            );
        }
        assert!(store_management().contains("/subscriptions"));
    }
}
