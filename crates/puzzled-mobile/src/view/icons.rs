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
