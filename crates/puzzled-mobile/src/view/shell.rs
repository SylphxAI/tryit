use super::*;
use crate::native::{Intent, PRODUCTS, Snapshot};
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
}
pub(super) type WorldUi = keel::ui::Binding<keel::World<Service>>;

pub(super) fn settings(
    screen: Signal<Screen, Write>,
    prefs: Signal<Prefs, Write>,
    current: Prefs,
    snapshot: &Snapshot,
    world: WorldUi,
    email: Signal<String, Write>,
    otp: Signal<String, Write>,
) -> Component {
    let l = current.locale;
    let p = super::editorial::Palette::new(match current.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => {
            environment()
                .get()
                .facets
                .accessibility
                .prefers_color_scheme
                == "dark"
        }
    });
    let mut list = vec![
        super::editorial::display(l.t("Preferences", "設定", "设置"), 23.),
        text(l.t("Appearance", "外觀", "外观")).font_weight(800),
        row![
            p.pill(
                l.t("System", "跟隨系統", "跟随系统"),
                current.theme == Theme::System
            )
            .flex(1.)
            .on_press(move |_| prefs.update(|p| p.theme = Theme::System)),
            p.pill(l.t("Light", "淺色", "浅色"), current.theme == Theme::Light)
                .flex(1.)
                .on_press(move |_| prefs.update(|p| p.theme = Theme::Light)),
            p.pill(l.t("Dark", "深色", "深色"), current.theme == Theme::Dark)
                .flex(1.)
                .on_press(move |_| prefs.update(|p| p.theme = Theme::Dark))
        ]
        .gap(SpaceRole::Xs),
        text(l.t("Language", "語言", "语言")).font_weight(800),
        keel::ui::row(
            [
                (Locale::En, "English"),
                (Locale::Hk, "繁體中文"),
                (Locale::Cn, "简体中文"),
            ]
            .map(|(locale, label)| {
                p.pill(label, current.locale == locale)
                    .text_size(13.)
                    .flex(1.)
                    .on_press(move |_| prefs.update(|p| p.locale = locale))
            }),
        )
        .gap(SpaceRole::Xs),
        p.control(if current.haptics {
            l.t("Haptics: On", "觸感：開", "触感：开")
        } else {
            l.t("Haptics: Off", "觸感：關", "触感：关")
        })
        .on_press(move |_| prefs.update(|p| p.haptics = !p.haptics)),
        send(
            &world,
            if current.reminders {
                l.t("Daily reminders: On", "每日提示：開", "每日提醒：开")
            } else {
                l.t("Daily reminders: Off", "每日提示：關", "每日提醒：关")
            },
            Intent::Reminder(!current.reminders),
        ),
        text(l.t(
            "Reminders are sent at 7 p.m. local time.",
            "提示於本地時間晚上 7 時發送。",
            "提醒在当地时间晚上 7 点发送。",
        )),
    ];
    list.push(account(screen, l, snapshot, world.clone(), email, otp));
    let open = world.clone();
    list.push(
        p.control(l.t(
            "Plans and Restore Purchases",
            "方案與還原購買項目",
            "方案与恢复购买",
        ))
        .on_press(move |_| {
            open.intent(Service::Native(Intent::Products));
            screen.set(Screen::Paywall);
        }),
    );
    list.push(link(
        &world,
        l.t("Manage Subscription", "管理訂閱", "管理订阅"),
        store_management(),
    ));
    list.push(link(
        &world,
        l.t("Privacy Policy", "私隱政策", "隐私政策"),
        l.legal(true),
    ));
    list.push(link(
        &world,
        l.t("Terms of Service", "服務條款", "服务条款"),
        l.legal(false),
    ));
    column(list).gap(SpaceRole::Sm)
}
pub(super) fn account(
    screen: Signal<Screen, Write>,
    l: Locale,
    snapshot: &Snapshot,
    world: WorldUi,
    email: Signal<String, Write>,
    otp: Signal<String, Write>,
) -> Component {
    let mut list = vec![
        super::editorial::display(l.t("Account", "帳戶", "账户"), 23.),
        text(l.t(
            "Sign in to sync daily streaks across devices. Practice stays on this device.",
            "登入即可跨裝置同步每日連勝。練習紀錄只留在這部裝置。",
            "登录即可跨设备同步每日连胜。练习记录只留在此设备。",
        )),
    ];
    if snapshot.signed_in {
        list.push(text(l.t("Signed in", "已登入", "已登录")).font_weight(800));
        list.push(send(
            &world,
            l.t("Sync guest progress", "同步訪客進度", "同步访客进度"),
            Intent::RetryAdopt,
        ));
        list.push(
            secondary(l.t("Delete Account", "刪除帳戶", "删除账户"))
                .on_press(move |_| screen.set(Screen::Delete)),
        );
    } else if snapshot.available {
        let apple = send(
            &world,
            l.t("Continue with Apple", "使用 Apple 繼續", "使用 Apple 继续"),
            Intent::SignIn(AuthProvider::Apple),
        );
        let google = send(
            &world,
            l.t(
                "Continue with Google",
                "使用 Google 繼續",
                "使用 Google 继续",
            ),
            Intent::SignIn(AuthProvider::Google),
        );
        if cfg!(target_os = "ios") {
            list.extend([apple, google]);
        } else {
            list.extend([google, apple]);
        }
        let send_email = world.clone();
        list.push(field(
            "account-email",
            l.t("Email address", "電郵地址", "电子邮件地址"),
            email,
        ));
        list.push(
            secondary(l.t("Send code", "發送驗證碼", "发送验证码"))
                .on_press(move |_| send_email.intent(Service::Native(Intent::Email(email.get())))),
        );
        if snapshot.flow {
            let verify = world.clone();
            list.push(field(
                "account-otp",
                l.t("Six-digit code", "六位數驗證碼", "六位数验证码"),
                otp,
            ));
            list.push(
                primary(l.t("Verify code", "確認驗證碼", "验证验证码"))
                    .on_press(move |_| verify.intent(Service::Native(Intent::Otp(otp.get())))),
            );
        }
    } else if !snapshot.available {
        list.push(text(l.t(
            "Sign-in is unavailable right now. You can keep playing.",
            "暫時無法登入，你仍然可以玩。",
            "暂时无法登录，你仍然可以玩。",
        )));
    }
    column(list).gap(SpaceRole::Sm)
}
fn field(id: &'static str, label: &str, value: Signal<String, Write>) -> Component {
    keel::ui::kit::text_field(
        id,
        value,
        keel::ui::kit::TextFieldProps {
            label: label.into(),
            ..Default::default()
        },
    )
}
pub(super) fn link(world: &WorldUi, label: &str, url: String) -> Component {
    let world = world.clone();
    secondary(label).on_press(move |_| world.intent(Service::Link(url.clone())))
}
pub(super) fn send(world: &WorldUi, label: &str, intent: Intent) -> Component {
    let world = world.clone();
    secondary(label).on_press(move |_| world.intent(Service::Native(intent.clone())))
}
fn store_management() -> String {
    if cfg!(target_os = "android") {
        "https://play.google.com/store/account/subscriptions?package=fun.tryit.app".into()
    } else {
        "https://apps.apple.com/account/subscriptions".into()
    }
}

pub(super) fn delete(
    screen: Signal<Screen, Write>,
    l: Locale,
    snapshot: &Snapshot,
    world: WorldUi,
) -> Component {
    let delete = world.clone();
    let mut parts=vec![heading(l.t("Delete Account?","刪除帳戶？","删除账户？")),
        text(l.t("Delete your Tryit account, saved games, and streaks. This action cannot be undone.","刪除 Tryit 帳戶、已儲存的遊戲及連勝紀錄。此操作無法復原。","删除 Tryit 账户、已保存的游戏和连胜记录。此操作无法撤销。")),
        text(l.t("Deleting Tryit does not cancel Apple or Google billing. Manage that subscription in your store first.","刪除 Tryit 不會取消 Apple 或 Google 的收費。請先到商店管理訂閱。","删除 Tryit 不会取消 Apple 或 Google 的收费。请先到商店管理订阅。")),
        link(&world,l.t("Manage Subscription","管理訂閱","管理订阅"),store_management())];
    if snapshot.signed_in && !snapshot.busy {
        parts.push(
            primary(l.t(
                "Permanently delete my account",
                "永久刪除我的帳戶",
                "永久删除我的账户",
            ))
            .on_press(move |_| delete.intent(Service::Native(Intent::Delete))),
        );
    }
    parts.push(
        secondary(l.t("Cancel", "取消", "取消")).on_press(move |_| screen.set(Screen::Stats)),
    );
    column(parts).gap(SpaceRole::Md)
}

pub(super) fn paywall(
    screen: Signal<Screen, Write>,
    l: Locale,
    snapshot: &Snapshot,
    world: WorldUi,
) -> Component {
    let mut list=vec![heading(l.t("Unlock every daily puzzle","解鎖所有每日謎題","解锁全部每日谜题")),
        text(l.t("Plus unlocks all 19 daily puzzles. Family includes the same access and the store's family sharing (Apple Family SKUs only).","Plus 解鎖 19 款每日謎題。家庭方案附有相同權益及商店的家庭共享功能（Apple 僅限家庭方案）。","Plus 解锁 19 款每日谜题。家庭方案包含相同权益及商店家庭共享功能（Apple 仅限家庭方案）。"))];
    if snapshot.entitled {
        list.push(text(l.t(
            "Your access is active.",
            "你的權益已生效。",
            "你的权益已生效。",
        )));
    }
    if !snapshot.signed_in {
        list.push(
            secondary(l.t(
                "Sign in to buy or restore",
                "登入後購買或還原",
                "登录后购买或恢复",
            ))
            .on_press(move |_| screen.set(Screen::Account)),
        );
    } else {
        for (sku, title, _) in PRODUCTS {
            if let Some((_, price)) = snapshot.prices.iter().find(|(id, _)| id == sku) {
                list.push(send(
                    &world,
                    &format!("{title} · {price}"),
                    Intent::Purchase(sku.into()),
                ));
            }
        }
        if snapshot.prices.is_empty() {
            list.push(send(
                &world,
                l.t("Load store prices", "讀取商店價格", "读取商店价格"),
                Intent::Products,
            ));
        }
        list.push(send(
            &world,
            l.t("Restore Purchases", "還原購買項目", "恢复购买"),
            Intent::Restore,
        ));
    }
    list.push(text(l.t("Monthly and annual plans renew unless cancelled in your store. The 3-Day Pass ends after 72 hours and does not renew.","月費及年費方案會自動續期，除非你在商店取消。3 日通行證於 72 小時後到期，不會續期。","月费及年费方案自动续订，除非你在商店取消。3 日通行证 72 小时后到期，不会续订。")));
    list.push(link(
        &world,
        l.t("Privacy Policy", "私隱政策", "隐私政策"),
        l.legal(true),
    ));
    list.push(link(
        &world,
        l.t("Terms of Service", "服務條款", "服务条款"),
        l.legal(false),
    ));
    column(list).gap(SpaceRole::Sm)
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
