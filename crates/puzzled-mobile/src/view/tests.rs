use super::*;
use keel::app::{AppHostEvent, LaunchSpec, NativePaintHostSession, SemanticSource};
use keel::storage::NativeFsKv;
use keel::ui::{SemanticAction, SemanticActionRequest, SemanticNode};
use keel_app::{HostDisplayMetrics, PointerAction, TouchPhase};
use std::{error::Error, fs::File, path::PathBuf};

type Test = std::result::Result<(), Box<dyn Error>>;

fn day() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap_or_default()
}

fn paint(host: &mut NativePaintHostSession) -> Test {
    host.tick(1.0 / 60.0);
    assert!(host.present_software()?.nonzero_pixels > 0);
    Ok(())
}

fn node(
    host: &NativePaintHostSession,
    label: &str,
) -> std::result::Result<SemanticNode, Box<dyn Error>> {
    host.semantic_snapshot()?
        .ok_or("missing native semantics")?
        .nodes
        .into_iter()
        .filter(|n| n.label.as_deref() == Some(label) && !n.is_clipped_out())
        .max_by(|a, b| a.bounds.height().total_cmp(&b.bounds.height()))
        .ok_or_else(|| format!("missing visible '{label}'").into())
}

fn activate(host: &mut NativePaintHostSession, label: &str) -> Test {
    let target = node(host, label)?;
    assert!(
        host.session_mut()
            .dispatch(AppHostEvent::Semantic {
                source: SemanticSource::NativeSemantics,
                request: SemanticActionRequest::new(target.id, SemanticAction::Activate),
            })
            .consumed,
        "{label} is not actionable"
    );
    paint(host)
}

fn session(
    theme: Theme,
    root: &std::path::Path,
) -> std::result::Result<NativePaintHostSession, Box<dyn Error>> {
    NativeFsKv::open(root)?;
    let root = root.to_path_buf();
    let app = LaunchSpec::new("Tryit")
        .with_config(crate::config())
        .try_launch(title_surface_with(
            move || {
                NativeFsKv::open(&root)
                    .ok()
                    .map(|kv| Box::new(kv) as Box<dyn KvPort>)
            },
            Prefs {
                theme,
                ..Prefs::default()
            },
            day,
        ))?;
    let mut host = NativePaintHostSession::headless(app)?;
    let fonts =
        keel_app::title_fonts::from_title_root(std::path::Path::new(env!("CARGO_MANIFEST_DIR")))?
            .ok_or("missing bundled Tryit fonts")?;
    host.session_mut().set_fonts(fonts);
    host.session_mut()
        .shell_mut()
        .set_safe_area(47., 0., 34., 0.);
    host.apply_display_metrics(HostDisplayMetrics::scripted(3., 390., 844., 60.))?;
    paint(&mut host)?;
    Ok(host)
}

fn capture(host: &NativePaintHostSession, name: &str) -> Test {
    assert_eq!(host.rgba_size(), (1170, 2532));
    if let Some(dir) = std::env::var_os("TRYIT_VISUAL_DIR") {
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        let mut encoder = png::Encoder::new(
            File::create(dir.join(format!("{name}@3x.png")))?,
            1170,
            2532,
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header()?.write_image_data(host.rgba())?;
    }
    Ok(())
}

/// Check final raster glyph pixels against the dominant local backing, not the
/// intended theme token. Antialiased edges needn't all meet the ratio; demand a
/// nontrivial solid-ink core and ignore the outer edge (pill borders / gutters).
fn rendered_contrast(host: &NativePaintHostSession, label: &str) -> Test {
    let target = node(host, label)?;
    let rect = target.bounds;
    let (width, height) = host.rgba_size();
    let left = ((rect.min.x + 2.) * 3.).max(0.) as u32;
    let right = ((rect.max.x - 2.) * 3.).min(width as f32) as u32;
    let top = ((rect.min.y + 2.) * 3.).max(0.) as u32;
    let bottom = ((rect.max.y - 2.) * 3.).min(height as f32) as u32;
    let mut colors = std::collections::BTreeMap::<[u8; 3], usize>::new();
    for y in top..bottom {
        for x in left..right {
            let i = ((y * width + x) * 4) as usize;
            if let Some(pixel) = host.rgba().get(i..i + 3) {
                *colors.entry([pixel[0], pixel[1], pixel[2]]).or_default() += 1;
            }
        }
    }
    let (&bg, _) = colors
        .iter()
        .max_by_key(|(_, count)| *count)
        .ok_or("empty contrast region")?;
    fn luminance(c: [u8; 3]) -> f64 {
        let [r, g, b] = c.map(|v| {
            let v = f64::from(v) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }
    let backing = luminance(bg) + 0.05;
    let strong = colors
        .iter()
        .filter(|(fg, _)| {
            let ink = luminance(**fg) + 0.05;
            backing.max(ink) / backing.min(ink) >= 4.5
        })
        .map(|(_, count)| count)
        .sum::<usize>();
    assert!(
        strong >= 20,
        "{label}: fewer than 20 solid-ink pixels reach 4.5:1 against #{:02x}{:02x}{:02x} in {rect:?}",
        bg[0],
        bg[1],
        bg[2]
    );
    Ok(())
}

fn ring_is_centered(host: &NativePaintHostSession) -> Test {
    let label = node(host, "0/3")?.bounds;
    let ring = node(host, "0 of 3 free daily picks used")?.bounds;
    let delta = (label.min + label.max) * 0.5 - (ring.min + ring.max) * 0.5;
    assert!(
        delta.x.abs() < 1.5 && delta.y.abs() < 1.5,
        "ring label is off center: {delta:?}"
    );
    Ok(())
}

#[test]
fn native_390x844_3x_guest_journeys() -> Test {
    let disk = tempfile::tempdir()?;
    let mut host = session(Theme::Light, disk.path())?;
    capture(&host, "01-today-light")?;
    for label in ["Today", "The puzzle shelf", "0/3", "Archive", "Stats"] {
        rendered_contrast(&host, label)?;
    }
    assert!(node(&host, "Sign in").is_err());
    ring_is_centered(&host)?;
    let tab = node(&host, "Archive")?;
    assert!(tab.bounds.height() >= 44. && tab.bounds.width() <= 390. && tab.bounds.max.y <= 810.);
    let dark_disk = tempfile::tempdir()?;
    let dark = session(Theme::Dark, dark_disk.path())?;
    capture(&dark, "02-today-dark")?;
    for label in ["Today", "The puzzle shelf", "0/3", "Archive", "Stats"] {
        rendered_contrast(&dark, label)?;
    }
    ring_is_centered(&dark)?;
    activate(&mut host, "Archive")?;
    rendered_contrast(&host, "Nov 3 – Dec 2")?;
    let subtitle = node(&host, "Choose a date to play its practice set.")?;
    let first = node(&host, "Tue, Nov 3")?;
    let last = node(&host, "Wed, Dec 2")?;
    let plus = node(&host, "Explore Tryit Plus")?;
    assert!(subtitle.bounds.max.y < first.bounds.min.y && last.bounds.max.y < plus.bounds.min.y);
    rendered_contrast(&host, "Explore Tryit Plus")?;
    capture(&host, "03-archive")?;
    activate(&mut host, "Stats")?;
    rendered_contrast(&host, "Personal bests")?;
    rendered_contrast(&host, "Appearance")?;
    for (label, active) in [
        ("System", false),
        ("Light", true),
        ("Dark", false),
        ("English", true),
        ("繁體中文", false),
        ("简体中文", false),
    ] {
        assert_eq!(
            node(&host, label)?.pressed,
            Some(keel::ui::Checked::from_bool(active))
        );
        rendered_contrast(&host, label)?;
    }
    capture(&host, "04-stats")?;
    host.session_mut().dispatch(AppHostEvent::Wheel {
        dx: 0.,
        dy: 680.,
        x: 195.,
        y: 680.,
    });
    paint(&mut host)?;
    let manage = node(&host, "Manage Subscription")?;
    assert!(
        manage.bounds.max.y + 12. < node(&host, "Stats")?.bounds.min.y,
        "subscription action overlaps the tab bar"
    );
    rendered_contrast(&host, "Manage Subscription")?;
    activate(&mut host, "Today")?;
    activate(&mut host, "Five · Play · Spotlight")?;
    paint(&mut host)?;
    rendered_contrast(&host, "Offline")?;
    assert!(node(&host, "Your guess").is_err());
    assert!(node(&host, "Share result").is_err());
    capture(&host, "05-five-keyboard")?;
    let seed = puzzled_core::puzzle_play::application::practice::practice_internal_seed(
        Game::Five.slug(),
        i64::from(day().to_epoch_days()),
    );
    let (_, solution) =
        puzzled_core::puzzle_play::generate::generate_seeded(Game::Five.slug(), seed, None)?;
    let answer = solution["word"]
        .as_str()
        .ok_or("fixture word")?
        .to_ascii_uppercase();
    let decoy = ["CRANE", "SLATE", "BRICK", "SOUND", "PLANT"]
        .into_iter()
        .find(|word| *word != answer && word.chars().any(|letter| answer.contains(letter)))
        .ok_or("no fixture decoy")?;
    for input in [decoy, answer.as_str()] {
        for letter in input.chars() {
            activate(&mut host, &letter.to_string()).or_else(|_| {
                for mark in [Mark::Absent, Mark::Present, Mark::Correct] {
                    let label = format!("{letter}, {}", mark.label());
                    if node(&host, &label).is_ok() {
                        return activate(&mut host, &label);
                    }
                }
                Err(format!("missing key {letter}").into())
            })?;
        }
        activate(&mut host, "Enter")?;
    }
    rendered_contrast(&host, "Nicely solved.")?;
    node(&host, "Next daily puzzle →")?;
    capture(&host, "09-win-sheet")?;
    let sync = "Saved on this device · Sign in to sync streak →";
    rendered_contrast(&host, sync)?;
    assert!(node(&host, "Retry saving to this device").is_err());
    let restarted = Store::open(
        Some(Box::new(NativeFsKv::open(disk.path())?)),
        Prefs::default(),
    );
    assert_eq!(restarted.journal.played(day(), Game::Five), Some(true));
    assert_eq!(restarted.journal.streak(day()), 1);
    activate(&mut host, sync)?;
    node(&host, "Account")?;
    activate(&mut host, "Today")?;
    activate(&mut host, "Numbers")?;
    activate(&mut host, "Sudoku · Play")?;
    paint(&mut host)?;
    rendered_contrast(&host, "Sudoku")?;
    rendered_contrast(&host, "Notes")?;
    let cells = host
        .semantic_snapshot()?
        .ok_or("missing Sudoku semantics")?
        .nodes
        .into_iter()
        .filter(|n| n.label.as_deref().is_some_and(|s| s.starts_with("Row ")))
        .collect::<Vec<_>>();
    assert_eq!(cells.len(), 81);
    for cell in &cells {
        assert!(
            (cell.bounds.width() - cell.bounds.height()).abs() < 0.15,
            "non-square Sudoku cell: {cell:?}"
        );
    }
    let first = |column| {
        cells
            .iter()
            .find(|c| {
                c.label
                    .as_deref()
                    .is_some_and(|s| s.starts_with(&format!("Row 1, column {column}")))
            })
            .map(|c| c.bounds)
    };
    let (two, three, four) = (
        first(2).ok_or("cell 2")?,
        first(3).ok_or("cell 3")?,
        first(4).ok_or("cell 4")?,
    );
    assert!(four.min.x - three.max.x > three.min.x - two.max.x + 2.);
    node(&host, "1")?;
    capture(&host, "06-sudoku")?;
    activate(&mut host, "Back to puzzles")?;
    activate(&mut host, "Spatial")?;
    activate(&mut host, "Block Slide · Play")?;
    paint(&mut host)?;
    rendered_contrast(&host, "0 moves")?;
    let gate = node(&host, "Exit gate")?;
    let target = node(&host, "Target block")?;
    let render_centered = host.last_paint_ops().iter().any(|op| {
        matches!(op,
        keel::paint::PaintOp::FillRect { x,w,color,.. }
            if *color == editorial::hex(0xDDD1BE) && (*x + *w / 2. - 195.).abs() < 1.)
    });
    assert!(
        render_centered,
        "Block Slide backdrop is not horizontally centered"
    );
    assert!(target.bounds.width() >= 44. && target.bounds.height() >= 44.);
    let board_area = host
        .last_paint_ops()
        .iter()
        .find_map(|op| match op {
            keel::paint::PaintOp::FillRect { y, h, color, .. }
                if *color == editorial::hex(0xDDD1BE) =>
            {
                Some((*y, *h))
            }
            _ => None,
        })
        .ok_or("Missing Block Slide backing")?;
    assert!(
        gate.bounds.min.y < board_area.0 + board_area.1
            && gate.bounds.max.y > board_area.0 + board_area.1
    );
    capture(&host, "07-block-slide")?;
    drag_slide_once(&mut host, true)?;
    node(&host, "1 move")?;
    activate(&mut host, "Undo")?;
    node(&host, "0 moves")?;
    drag_slide_once(&mut host, false)?;
    node(&host, "1 move")?;
    activate(&mut host, "Back to puzzles")?;
    activate(&mut host, "Archive")?;
    activate(&mut host, "Mon, Nov 9")?;
    host.session_mut().dispatch(AppHostEvent::Wheel {
        dx: 0.,
        dy: 500.,
        x: 195.,
        y: 650.,
    });
    paint(&mut host)?;
    activate(&mut host, "Word Groups · Practice")?;
    rendered_contrast(&host, "Practice")?;
    assert!(node(&host, "Offline").is_err());
    paint(&mut host)?;
    rendered_contrast(&host, "4 mistakes left")?;
    // A real, reproducible practice edition: fruit, colors, planets and card suits.
    let fixture = chrono::NaiveDate::from_ymd_opt(2026, 11, 9).ok_or("bad store fixture day")?;
    let run = Journal::default().open(fixture, Game::WordGroups)?;
    assert!(
        crate::boards::strings(&run.data["words"])
            .iter()
            .any(|w| w == "APPLE")
    );
    let tiles = crate::boards::strings(&run.data["words"])
        .into_iter()
        .map(|word| node(&host, &word))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    assert_eq!(tiles.len(), 16);
    for row in tiles.chunks(4) {
        assert!(row.iter().all(
            |n| (n.bounds.min.y - row[0].bounds.min.y).abs() < 0.15 && n.bounds.height() >= 44.
        ));
        assert!(
            row.windows(2)
                .all(|pair| pair[0].bounds.max.x < pair[1].bounds.min.x)
        );
    }
    capture(&host, "08-word-groups")?;
    Ok(())
}

fn drag_slide_once(host: &mut NativePaintHostSession, touch: bool) -> Test {
    use puzzled_core::puzzle_play::block_slide::{Direction as D, can_move};
    let run = Journal::default().open(day(), Game::BlockSlide)?;
    let blocks = crate::boards::blocks(&run.data, &[]);
    let (width, height) = (
        run.data["gridWidth"].as_i64().unwrap_or_default() as i32,
        run.data["gridHeight"].as_i64().unwrap_or_default() as i32,
    );
    let source = crate::boards::items(&run.data["blocks"]);
    let (block, dir) = blocks
        .iter()
        .filter(|b| !b.is_target)
        .find_map(|block| {
            [D::Left, D::Right, D::Up, D::Down]
                .into_iter()
                .find(|&dir| can_move(&blocks, &block.id, dir, width, height))
                .map(|d| (block, d))
        })
        .ok_or("no movable non-target fixture block")?;
    let slot = source
        .iter()
        .position(|v| v["id"].as_str() == Some(block.id.as_str()))
        .ok_or("no fixture block id")?;
    let bounds = node(host, &format!("Block {}", slot + 1))?.bounds;
    let center = (bounds.min + bounds.max) * 0.5;
    let (dx, dy) = dir.delta();
    for (i, (pointer, phase)) in [
        (PointerAction::Down, TouchPhase::Start),
        (PointerAction::Move, TouchPhase::Move),
        (PointerAction::Up, TouchPhase::End),
    ]
    .into_iter()
    .enumerate()
    {
        let step = i.min(1) as f32 * 25.;
        let (x, y) = (center.x + dx as f32 * step, center.y + dy as f32 * step);
        let input = if touch {
            AppHostEvent::Touch { id: 1, phase, x, y }
        } else {
            AppHostEvent::Pointer {
                action: pointer,
                x,
                y,
            }
        };
        host.session_mut().dispatch(input);
    }
    paint(host)
}

#[test]
fn disconnected_board_is_not_queued_as_a_ranked_finish() -> Test {
    let journal = Journal::default();
    let run = journal.open(day(), Game::Five)?;
    assert!(run.ranked_guess("CRANE").is_none());
    assert!(run.pending().is_none());
    assert!(!run.is_daily());
    Ok(())
}
