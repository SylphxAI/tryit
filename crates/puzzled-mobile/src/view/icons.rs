//! Tryit's line icons: one 24-unit grid, round 2-unit strokes, drawn as
//! vectors so they stay crisp at @3x and take any ink.
use keel::paint::PaintOp;
use keel::prelude::*;
use keel::ui::kit::paint_canvas;
use keel::vector::{LineCap, LineJoin, Path, PathDraw, Stroke};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Icon {
    Back,
    Forward,
    Undo,
    Reset,
    Hint,
    Notes,
    Erase,
    Today,
    Archive,
    Stats,
    Gear,
    Haptics,
    Bell,
    Appearance,
    Globe,
    Mail,
    Check,
    Sync,
    Warning,
    Card,
    Shield,
    Document,
    Trash,
    Crown,
    Person,
}

impl Icon {
    fn strokes(self) -> &'static [&'static str] {
        match self {
            Self::Back => &["M 15 5 L 8 12 L 15 19"],
            Self::Forward => &["M 9 5 L 16 12 L 9 19"],
            Self::Undo => &[
                "M 8.5 4.5 L 4 9 L 8.5 13.5",
                "M 4 9 L 14.5 9 C 17.8 9 20 11.4 20 14.5 C 20 17.6 17.8 20 14.5 20 L 10 20",
            ],
            Self::Reset => &[
                "M 4.6 13.4 A 7.6 7.6 0 1 0 6.6 6.6",
                "M 6.2 2.8 L 6.6 6.8 L 10.6 6.4",
            ],
            Self::Hint => &[
                "M 9.2 18 L 14.8 18",
                "M 10.2 21 L 13.8 21",
                "M 12 3 C 8.2 3 5.6 5.9 5.6 9.2 C 5.6 11.5 6.8 13.1 8.3 14.4 C 8.9 14.9 9.2 15.4 9.2 15.9 L 14.8 15.9 C 14.8 15.4 15.1 14.9 15.7 14.4 C 17.2 13.1 18.4 11.5 18.4 9.2 C 18.4 5.9 15.8 3 12 3 Z",
            ],
            Self::Notes => &[
                "M 4 20 L 4.8 16.2 L 15.6 5.4 L 18.6 8.4 L 7.8 19.2 Z",
                "M 13.4 7.6 L 16.4 10.6",
            ],
            Self::Erase => &[
                "M 9 5 L 20 5 L 20 19 L 9 19 L 3 12 Z",
                "M 11.5 9 L 16.5 15",
                "M 16.5 9 L 11.5 15",
            ],
            Self::Today => &[
                "M 4 4 L 10.5 4 L 10.5 10.5 L 4 10.5 Z",
                "M 13.5 4 L 20 4 L 20 10.5 L 13.5 10.5 Z",
                "M 4 13.5 L 10.5 13.5 L 10.5 20 L 4 20 Z",
                "M 13.5 13.5 L 20 13.5 L 20 20 L 13.5 20 Z",
            ],
            Self::Archive => &[
                "M 4 6 L 20 6 L 20 20 L 4 20 Z",
                "M 4 10.5 L 20 10.5",
                "M 8.5 3 L 8.5 7.5",
                "M 15.5 3 L 15.5 7.5",
            ],
            Self::Stats => &["M 6 20 L 6 13", "M 12 20 L 12 5", "M 18 20 L 18 10"],
            Self::Gear => &[
                "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
                "M 15 12 A 3 3 0 1 1 9 12 A 3 3 0 1 1 15 12 Z",
            ],
            Self::Haptics => &[
                "M2 8l2 2-2 2 2 2-2 2",
                "M22 8l-2 2 2 2-2 2 2 2",
                "M9 5h6a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1z",
            ],
            Self::Bell => &[
                "M10.268 21a2 2 0 0 0 3.464 0",
                "M3.262 15.326A1 1 0 0 0 4 17h16a1 1 0 0 0 .74-1.673C19.41 13.956 18 12.499 18 8A6 6 0 0 0 6 8c0 4.499-1.411 5.956-2.738 7.326",
            ],
            Self::Appearance => &[
                "M 22 12 A 10 10 0 1 1 2 12 A 10 10 0 1 1 22 12 Z",
                "M12 18a6 6 0 0 0 0-12v12z",
            ],
            Self::Globe => &[
                "M 22 12 A 10 10 0 1 1 2 12 A 10 10 0 1 1 22 12 Z",
                "M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20",
                "M2 12h20",
            ],
            Self::Mail => &[
                "M4 4h16a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
                "M22 7l-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 7",
            ],
            Self::Check => &["M20 6L9 17l-5-5"],
            Self::Sync => &[
                "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8",
                "M21 3v5h-5",
                "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16",
                "M8 16H3v5",
            ],
            Self::Warning => &[
                "M21.73 18l-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3",
                "M12 9v4",
                "M12 17h.01",
            ],
            Self::Card => &[
                "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
                "M2 10h20",
            ],
            Self::Shield => &[
                "M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z",
            ],
            Self::Document => &[
                "M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7z",
                "M14 2v4a2 2 0 0 0 2 2h4",
                "M16 13H8",
                "M16 17H8",
            ],
            Self::Trash => &[
                "M3 6h18",
                "M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6",
                "M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2",
            ],
            Self::Person => &[
                "M19 21v-2a4 4 0 0 0-4-4H9a4 4 0 0 0-4 4v2",
                "M 16 7 A 4 4 0 1 1 8 7 A 4 4 0 1 1 16 7 Z",
            ],
            Self::Crown => &[
                "M11.562 3.266a.5.5 0 0 1 .876 0L15.39 8.87a1 1 0 0 0 1.516.294L21.183 5.5a.5.5 0 0 1 .798.519l-2.834 10.246a1 1 0 0 1-.956.734H5.81a1 1 0 0 1-.957-.734L2.02 6.02a.5.5 0 0 1 .798-.519l4.276 3.664a1 1 0 0 0 1.516-.294z",
                "M5 21h14",
            ],
        }
    }

    fn ops(self, ink: Srgba, weight: f32) -> Vec<PaintOp> {
        let stroke = Stroke::new(weight)
            .cap(LineCap::Round)
            .join(LineJoin::Round);
        self.strokes()
            .iter()
            .filter_map(|d| Path::from_svg(d).ok())
            .map(|path| PathDraw::stroke(path, stroke.clone(), ink).into())
            .collect()
    }
}

/// An icon of `size` logical points. `id` must be unique on screen.
pub(super) fn icon(id: &str, icon: Icon, size: f32, ink: Srgba) -> Component {
    paint_canvas(id, Vec2::new(24., 24.), signal(icon.ops(ink, 2.)))
        .build()
        .width(size)
        .height(size)
}

/// The streak flame: a filled two-tone glyph.
pub(super) fn flame(id: &str, size: f32, outer: Srgba, inner: Srgba) -> Component {
    fn shape(d: &str, fill: Srgba) -> Option<PaintOp> {
        Some(PathDraw::fill(Path::from_svg(d).ok()?, fill).into())
    }
    let ops = [
        shape(
            "M 9 1 C 15 4 17 8 16 11 C 19 9 20 7 20 7 C 24 15 20 23 12 23 C 6 23 2 19 2 14 C 2 10 5 7 6 6 C 6 10 8 10 8 10 C 10 7 10 4 9 1 Z",
            outer,
        ),
        shape(
            "M 12 13 C 14 16 17 17 16 20 C 15 22 10 23 9 20 C 8 18 10 15 12 13 Z",
            inner,
        ),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    paint_canvas(id, Vec2::new(24., 24.), signal(ops))
        .build()
        .width(size)
        .height(size)
}

/// Sign-in provider marks, filled per each provider's brand guidelines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mark {
    Apple,
    Google,
}

/// A provider mark of `size` points. Apple takes `ink` (white on black, black
/// on white per HIG); Google always keeps its four brand colours.
pub(super) fn mark(id: &str, mark: Mark, size: f32, ink: Srgba) -> Component {
    fn hex(rgb: u32) -> Srgba {
        Srgba::rgb(
            ((rgb >> 16) & 255) as f32 / 255.,
            ((rgb >> 8) & 255) as f32 / 255.,
            (rgb & 255) as f32 / 255.,
        )
    }
    let shapes: &[(&str, Option<u32>)] = match mark {
        Mark::Apple => &[(
            "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701",
            None,
        )],
        Mark::Google => &[
            (
                "M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z",
                Some(0x4285F4),
            ),
            (
                "M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z",
                Some(0x34A853),
            ),
            (
                "M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z",
                Some(0xFBBC05),
            ),
            (
                "M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z",
                Some(0xEA4335),
            ),
        ],
    };
    let ops = shapes
        .iter()
        .filter_map(|(d, fill)| {
            let path = Path::from_svg(d).ok()?;
            Some(PathDraw::fill(path, fill.map_or(ink, hex)).into())
        })
        .collect::<Vec<PaintOp>>();
    paint_canvas(id, Vec2::new(24., 24.), signal(ops))
        .build()
        .width(size)
        .height(size)
}
