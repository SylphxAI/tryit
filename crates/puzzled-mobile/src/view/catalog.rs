//! The editorial catalogue: one visual identity and a short rule for each game.
use super::{Game, shell::Locale};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Filter {
    #[default]
    All,
    Words,
    Logic,
    Numbers,
    Spatial,
}

impl Filter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Words,
        Self::Logic,
        Self::Numbers,
        Self::Spatial,
    ];

    pub fn label(self, l: Locale) -> &'static str {
        match self {
            Self::All => l.t("All", "全部", "全部"),
            Self::Words => l.t("Words", "文字", "文字"),
            Self::Logic => l.t("Logic", "邏輯", "逻辑"),
            Self::Numbers => l.t("Numbers", "數字", "数字"),
            Self::Spatial => l.t("Spatial", "空間", "空间"),
        }
    }
}

pub(super) struct Edition {
    pub game: Game,
    pub filter: Filter,
    pub color: u32,
    pub art: [&'static str; 4],
    pub line: [&'static str; 3],
    pub mins: u8,
}

impl Edition {
    pub fn line(&self, l: Locale) -> &'static str {
        l.t(self.line[0], self.line[1], self.line[2])
    }
}

macro_rules! editions {
    ($($game:ident $filter:ident $color:literal $mins:literal [$($art:literal),+] [$($line:literal),+];)+) => {
        pub(super) const EDITIONS: [Edition; 19] = [$(Edition { game: Game::$game,
            filter: Filter::$filter, color: $color, mins: $mins, art: [$($art),+], line: [$($line),+] }),+];
    }
}

// Four rows of a hand-authored, answer-free miniature. 0 = paper, + = ink,
// # = soft ink, other characters = a letter, number or symbol on a tile.
editions! {
    Five Words 0x9DE0B5 2 ["0 0 0 0 0", "T R Y I T", "# + # + #", "_ _ _ _ _"] ["Find the secret word", "猜出五字母單詞", "猜出五字母单词"];
    WordGroups Logic 0xCDBCF6 5 ["+ + # #", "+ + # #", "_ _ 0 0", "_ _ 0 0"] ["Spot the connection", "找出詞語關聯", "找出词语关联"];
    WordHive Words 0xF5CB6D 5 ["0 O N 0", "H + E Y", "0 B E 0", "0 0 0 0"] ["Make words from seven", "用七個字母組詞", "用七个字母组词"];
    Crossword Words 0xAECBF5 5 ["1 _ + 2", "_ + + _", "3 _ _ _", "+ + _ +"] ["Follow the clues", "循提示填字", "循提示填字"];
    Sudoku Numbers 0x96DFDB 8 ["3 _ 2 _", "_ 4 _ 1", "1 _ 3 _", "_ 2 _ 4"] ["Give each digit a place", "每格都有一個數字", "每格都有一个数字"];
    Nonogram Logic 0xF6ADD0 6 ["_ + + _", "+ + + +", "+ + + +", "_ + + _"] ["Uncover the picture", "填格揭開圖案", "填格揭开图案"];
    WordLadder Words 0xF7B98F 4 ["S T E P", "0 _ 0 _", "0 _ 0 _", "J U M P"] ["One letter at a time", "每次改一個字母", "每次改一个字母"];
    Arithmo Numbers 0xC8DF8F 4 ["0 0 0 0", "2 × 3 0", "0 = 6 0", "0 0 0 0"] ["Make the maths work", "找出正確等式", "找出正确等式"];
    PatternMatch Logic 0xB4DDF6 4 ["○ # △ 0", "○ # △ 0", "○ # △ 0", "0 0 0 0"] ["Find the matching trio", "配出三張一組", "配出三张一组"];
    BlockSlide Spatial 0xBCC5E5 5 ["+ + 0 #", "0 _ _ #", "0 _ _ 0", "# # → 0"] ["Slide to the exit", "滑動方塊到出口", "滑动方块到出口"];
    Crowns Logic 0xD5B1E3 5 ["# # + _", "♛ # + _", "_ _ + ♛", "_ + + +"] ["Crown every region", "每區放一頂皇冠", "每区放一顶皇冠"];
    Duo Logic 0xF2D694 5 ["☀ ☾ _ ☀", "_ ☀ ☾ _", "☾ _ ☀ ☾", "_ ☾ _ ☀"] ["Balance sun and moon", "平衡太陽和月亮", "平衡太阳和月亮"];
    WordBox Words 0x9ED6CC 5 ["0 A T 0", "P 0 0 H", "E 0 0 S", "0 O W 0"] ["Link the four sides", "連起四邊字母", "连起四边字母"];
    QuadWords Words 0xF1AAB0 6 ["+ # _ +", "# + + #", "_ + # _", "+ _ _ #"] ["Four words, one guess", "一猜玩四盤", "一猜玩四盘"];
    KillerSudoku Numbers 0xEAA4A0 9 ["4 # 8 _", "# # _ _", "7 + 5 0", "+ + 0 0"] ["Make each cage add up", "讓每區加總正確", "让每区加总正确"];
    Cryptogram Words 0xDDB9EA 5 ["? → T 0", "X → R 0", "0 _ _ 0", "0 0 _ 0"] ["Crack the quote", "破解名句密碼", "破解名句密码"];
    WordSearch Spatial 0xA6D8E9 5 ["S C A N", "_ _ _ _", "_ _ _ _", "_ _ _ _"] ["Trace hidden words", "連出隱藏單詞", "连出隐藏单词"];
    NumberPath Spatial 0xB6CFAC 5 ["1 + + 2", "_ _ _ +", "3 + + +", "+ + + 4"] ["Connect every square", "一筆走遍每格", "一笔走遍每格"];
    PipPlace Spatial 0xF3BAA1 6 ["• • _ _", "• • _ _", "_ _ • 0", "_ _ 0 •"] ["Fit the dominoes", "放對每塊骨牌", "放对每块骨牌"];
}

pub(super) fn spotlight(day: chrono::NaiveDate) -> &'static Edition {
    // Fixed editorial rotation, independent of user state or any puzzle answer.
    let anchor = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap_or_default();
    &EDITIONS[(day - anchor).num_days().rem_euclid(EDITIONS.len() as i64) as usize]
}
