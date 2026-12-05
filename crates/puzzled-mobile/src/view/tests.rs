use super::*;
use keel::app::{AppHostEvent, LaunchSpec, NativePaintHostSession};
use keel::storage::NativeFsKv;
use keel::ui::SemanticNode;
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

/// A real finger tap: Start, optionally a rebuild of the whole tree while the
/// finger is down (a worker reply landing), then End at the same point.
fn touch(host: &mut NativePaintHostSession, label: &str, rebuild: bool) -> Test {
    let b = node(host, label)?.bounds;
    let (x, y) = ((b.min.x + b.max.x) / 2., (b.min.y + b.max.y) / 2.);
    host.session_mut().dispatch(AppHostEvent::Touch {
        id: 7,
        phase: TouchPhase::Start,
        x,
        y,
    });
    host.tick(1.0 / 60.0);
    if rebuild {
        let mut native = host
            .session_mut()
            .resource_mut::<Native>()
            .ok_or("missing Native")?;
        native.ui.streak = Some(native.ui.streak.unwrap_or_default() + 1);
        drop(native);
        host.tick(1.0 / 60.0);
        host.tick(1.0 / 60.0);
    }
    host.session_mut().dispatch(AppHostEvent::Touch {
        id: 7,
        phase: TouchPhase::End,
        x,
        y,
    });
    paint(host)
}

/// Scroll the current screen until `label` is fully visible above the tab bar.
fn reveal(host: &mut NativePaintHostSession, label: &str) -> Test {
    for _ in 0..30 {
        if let Ok(n) = node(host, label)
            && n.bounds.min.y >= 60.
            && n.bounds.max.y <= 740.
        {
            return Ok(());
        }
        let below = node(host, label).map_or(true, |n| n.bounds.min.y >= 60.);
        host.session_mut().dispatch(AppHostEvent::Wheel {
            dx: 0.,
            dy: if below { 160. } else { -160. },
            x: 195.,
            y: 420.,
        });
        paint(host)?;
    }
    Err(format!("could not scroll '{label}' into view").into())
}

fn back_home(host: &mut NativePaintHostSession) -> Test {
    touch(host, "Back to puzzles", false)?;
    node(host, "Today")?;
    Ok(())
}

fn title(game: Game) -> &'static str {
    shell::game_copy(game, shell::Locale::En).0
}

#[test]
fn every_puzzle_card_opens_by_touch_even_when_the_tree_rebuilds_mid_tap() -> Test {
    let disk = tempfile::tempdir()?;
    let mut host = session(Theme::Light, disk.path())?;
    for (i, game) in Game::ALL.into_iter().enumerate() {
        let label = format!("{} · Play", title(game));
        reveal(&mut host, &label)?;
        touch(&mut host, &label, i % 2 == 0)?;
        node(&host, "Back to puzzles")
            .map_err(|_| format!("{} did not open from a touch", title(game)))?;
        node(&host, title(game))?;
        // Every board offers Hint; boards with editable state offer Reset.
        node(&host, "Hint").map_err(|_| format!("{} has no Hint", title(game)))?;
        assert!(node(&host, "Try again").is_err() && node(&host, "Play offline").is_err());
        back_home(&mut host)?;
        host.session_mut().dispatch(AppHostEvent::Wheel {
            dx: 0.,
            dy: -4000.,
            x: 195.,
            y: 420.,
        });
        paint(&mut host)?;
    }
    Ok(())
}

#[test]
fn a_refused_or_failed_daily_open_plays_the_local_board_instead_of_an_error_wall() -> Test {
    for error in [
        crate::api::Error::Rejected(503),
        crate::api::Error::Rejected(402),
        crate::api::Error::Invalid,
        crate::api::Error::UncertainStart,
    ] {
        let disk = tempfile::tempdir()?;
        let mut host = session(Theme::Light, disk.path())?;
        let b = node(&host, "Sudoku · Play")
            .or_else(|_| {
                reveal(&mut host, "Sudoku · Play")?;
                node(&host, "Sudoku · Play")
            })?
            .bounds;
        let (x, y) = ((b.min.x + b.max.x) / 2., (b.min.y + b.max.y) / 2.);
        for phase in [TouchPhase::Start, TouchPhase::End] {
            host.session_mut()
                .dispatch(AppHostEvent::Touch { id: 3, phase, x, y });
        }
        // The production failure: the server answers the open with an error
        // (e.g. 503 guest_issuance_unavailable) before the board exists.
        host.session_mut()
            .resource_mut::<Native>()
            .ok_or("missing Native")?
            .ui
            .daily = Some((1, Err(error)));
        paint(&mut host)?;
        paint(&mut host)?;
        let cells = host
            .semantic_snapshot()?
            .ok_or("missing semantics")?
            .nodes
            .into_iter()
            .filter(|n| n.label.as_deref().is_some_and(|s| s.starts_with("Row ")))
            .count();
        assert_eq!(cells, 81, "{error:?} did not open a playable Sudoku");
        assert!(
            node(&host, "Try again").is_err(),
            "{error:?} shows an error wall"
        );
    }
    Ok(())
}

#[test]
fn native_390x844_3x_journeys_and_screenshots() -> Test {
    let disk = tempfile::tempdir()?;
    let mut host = session(Theme::Light, disk.path())?;
    capture(&host, "01-today-light")?;
    for label in ["Today", "Archive", "Stats"] {
        rendered_contrast(&host, label)?;
    }
    assert!(node(&host, "Sign in").is_err());
    let tab = node(&host, "Archive")?;
    assert!(tab.bounds.height() >= 44. && tab.bounds.max.y <= 810.);
    reveal(&mut host, "Sudoku · Play")?;
    capture(&host, "02-today-shelf-light")?;
    let dark_disk = tempfile::tempdir()?;
    let mut dark = session(Theme::Dark, dark_disk.path())?;
    capture(&dark, "03-today-dark")?;
    for label in ["Today", "Archive", "Stats"] {
        rendered_contrast(&dark, label)?;
    }

    // Five: custom keyboard, a real wrong guess, Hint, then the win sheet.
    host.session_mut().dispatch(AppHostEvent::Wheel {
        dx: 0.,
        dy: -4000.,
        x: 195.,
        y: 420.,
    });
    paint(&mut host)?;
    touch(&mut host, "Five · Play · Spotlight", true)?;
    assert!(node(&host, "Your guess").is_err());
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
    let decoys = ["CRANE", "SLATE", "BRICK", "SOUND", "PLANT"]
        .into_iter()
        .filter(|word| *word != answer)
        .take(2)
        .collect::<Vec<_>>();
    // Graded tiles share their key's label; the key is the lowest match.
    let press_key = |host: &mut NativePaintHostSession, letter: char| -> Test {
        let labels = std::iter::once(letter.to_string()).chain(
            [Mark::Absent, Mark::Present, Mark::Correct]
                .map(|mark| format!("{letter}, {}", mark.label())),
        );
        let nodes = host.semantic_snapshot()?.ok_or("missing semantics")?.nodes;
        let key = nodes
            .into_iter()
            .filter(|n| {
                !n.is_clipped_out()
                    && n.bounds.min.y > 560.
                    && labels
                        .clone()
                        .any(|l| n.label.as_deref() == Some(l.as_str()))
            })
            .max_by(|a, b| a.bounds.min.y.total_cmp(&b.bounds.min.y))
            .ok_or_else(|| format!("missing key {letter}"))?;
        let b = key.bounds;
        let (x, y) = ((b.min.x + b.max.x) / 2., (b.min.y + b.max.y) / 2.);
        for phase in [TouchPhase::Start, TouchPhase::End] {
            host.session_mut()
                .dispatch(AppHostEvent::Touch { id: 5, phase, x, y });
        }
        paint(host)
    };
    for word in &decoys {
        for letter in word.chars() {
            press_key(&mut host, letter)?;
        }
        touch(&mut host, "Enter", false)?;
    }
    touch(&mut host, "Hint", false)?;
    for letter in answer.chars().take(2) {
        press_key(&mut host, letter)?;
    }
    // The bottom key row clears the 34pt home indicator, and letters sit
    // vertically centred in their keycaps.
    let enter = node(&host, "Enter")?.bounds;
    assert!(
        enter.max.y <= 844. - 34.,
        "keyboard under home indicator: {enter:?}"
    );
    for key in ["Q", "M"] {
        let cap = node(&host, key)?.bounds;
        let glyph = host
            .semantic_snapshot()?
            .ok_or("missing semantics")?
            .nodes
            .into_iter()
            .filter(|n| n.label.as_deref() == Some(key) && n.bounds.height() < cap.height())
            .map(|n| n.bounds)
            .find(|b| b.min.x >= cap.min.x && b.max.x <= cap.max.x);
        if let Some(glyph) = glyph {
            let offset = (glyph.min.y + glyph.max.y) / 2. - (cap.min.y + cap.max.y) / 2.;
            assert!(offset.abs() < 2., "{key} glyph is off centre by {offset}");
        }
    }
    capture(&host, "04-five-keyboard")?;
    touch(&mut host, "Reset", false)?;
    for letter in answer.chars() {
        press_key(&mut host, letter)?;
    }
    touch(&mut host, "Enter", false)?;
    rendered_contrast(&host, "Nicely solved.")?;
    node(&host, "Next daily puzzle →")?;
    capture(&host, "05-win-sheet")?;
    let restarted = Store::open(
        Some(Box::new(NativeFsKv::open(disk.path())?)),
        Prefs::default(),
    );
    assert_eq!(restarted.journal.played(day(), Game::Five), Some(true));
    touch(&mut host, "Back to puzzles", false)?;

    // Sudoku: number pad, select by touch, enter, Undo, Hint, Reset.
    reveal(&mut host, "Sudoku · Play")?;
    touch(&mut host, "Sudoku · Play", false)?;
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
        assert!(cell.bounds.min.x >= 0. && cell.bounds.max.x <= 390.);
    }
    let empty = cells
        .iter()
        .find(|c| c.label.as_deref().is_some_and(|s| s.ends_with(": empty")))
        .and_then(|c| c.label.clone())
        .ok_or("no empty Sudoku cell")?;
    touch(&mut host, &empty, false)?;
    touch(&mut host, "5", false)?;
    let filled = empty.replace(": empty", ": 5");
    node(&host, &filled)?;
    touch(&mut host, "Undo", false)?;
    node(&host, &empty)?;
    touch(&mut host, "Hint", false)?;
    touch(&mut host, "Hint", false)?;
    capture(&host, "06-sudoku")?;
    touch(&mut host, "Reset", false)?;
    node(&host, &empty)?;
    touch(&mut host, "Back to puzzles", false)?;

    // Crowns and Word Groups (logic), Block Slide (spatial).
    reveal(&mut host, "Crowns · Play")?;
    touch(&mut host, "Crowns · Play", false)?;
    touch(&mut host, "Row 1, column 1, region 1: empty", false)
        .or_else(|_| touch(&mut host, "Hint", false))?;
    capture(&host, "07-crowns")?;
    touch(&mut host, "Back to puzzles", false)?;
    reveal(&mut host, "Word Groups · Play")?;
    touch(&mut host, "Word Groups · Play", false)?;
    rendered_contrast(&host, "4 mistakes left")?;
    capture(&host, "08-word-groups")?;
    touch(&mut host, "Back to puzzles", false)?;
    reveal(&mut host, "Block Slide · Play")?;
    touch(&mut host, "Block Slide · Play", false)?;
    node(&host, "0 moves")?;
    let target = node(&host, "Target block")?;
    assert!(target.bounds.width() >= 44. && target.bounds.height() >= 44.);
    drag_slide_once(&mut host, true)?;
    node(&host, "1 move")?;
    touch(&mut host, "Undo", false)?;
    node(&host, "0 moves")?;
    capture(&host, "09-block-slide")?;
    touch(&mut host, "Back to puzzles", false)?;

    // Archive: pick a date, open a practice edition.
    touch(&mut host, "Archive", false)?;
    rendered_contrast(&host, "Archive")?;
    touch(&mut host, "Mon, Nov 9", false)?;
    capture(&host, "10-archive")?;
    reveal(&mut host, "Word Groups · Practice")?;
    touch(&mut host, "Word Groups · Practice", false)?;
    let fixture = chrono::NaiveDate::from_ymd_opt(2026, 11, 9).ok_or("bad fixture day")?;
    let run = Journal::default().open(fixture, Game::WordGroups)?;
    for word in crate::boards::strings(&run.data["words"]) {
        node(&host, &word)?;
    }
    touch(&mut host, "Back to puzzles", false)?;

    // Stats, then Settings behind the gear.
    touch(&mut host, "Stats", false)?;
    rendered_contrast(&host, "Personal bests")?;
    capture(&host, "11-stats")?;
    touch(&mut host, "Settings", false)?;
    for (label, active) in [("System", false), ("Light", true), ("Dark", false)] {
        assert_eq!(
            node(&host, label)?.pressed,
            Some(keel::ui::Checked::from_bool(active))
        );
    }
    reveal(&mut host, "Manage Subscription")?;
    assert!(
        node(&host, "Manage Subscription")?.bounds.max.y + 12. < node(&host, "Stats")?.bounds.min.y
    );
    touch(&mut host, "Back", false)?;
    node(&host, "Personal bests")?;

    // Dark boards.
    reveal(&mut dark, "Sudoku · Play")?;
    touch(&mut dark, "Sudoku · Play", false)?;
    touch(&mut dark, "Hint", false)?;
    capture(&dark, "12-sudoku-dark")?;
    touch(&mut dark, "Back to puzzles", false)?;
    dark.session_mut().dispatch(AppHostEvent::Wheel {
        dx: 0.,
        dy: -4000.,
        x: 195.,
        y: 420.,
    });
    paint(&mut dark)?;
    touch(&mut dark, "Five · Play · Spotlight", false)?;
    capture(&dark, "13-five-dark")?;
    touch(&mut dark, "Back to puzzles", false)?;
    touch(&mut dark, "Stats", false)?;
    capture(&dark, "14-stats-dark")?;
    Ok(())
}

fn native(host: &mut NativePaintHostSession, edit: impl FnOnce(&mut Snapshot)) -> Test {
    let mut native = host
        .session_mut()
        .resource_mut::<Native>()
        .ok_or("missing Native")?;
    edit(&mut native.ui);
    drop(native);
    paint(host)?;
    paint(host)
}

fn scroll_by(host: &mut NativePaintHostSession, dy: f32) -> Test {
    host.session_mut().dispatch(AppHostEvent::Wheel {
        dx: 0.,
        dy,
        x: 195.,
        y: 420.,
    });
    paint(host)
}

fn checked(
    host: &NativePaintHostSession,
    label: &str,
) -> std::result::Result<bool, Box<dyn Error>> {
    Ok(node(host, label)?.checked == Some(keel::ui::Checked::from_bool(true)))
}

/// Every shell surface (Stats, Settings, Account, Paywall, Delete) by real
/// touch, in Light and Dark, with each captured at 1170×2532.
#[test]
fn shell_surfaces_light_and_dark_3x() -> Test {
    for (theme, tone) in [(Theme::Light, "light"), (Theme::Dark, "dark")] {
        let disk = tempfile::tempdir()?;
        let mut host = session(theme, disk.path())?;
        native(&mut host, |ui| {
            ui.available = true;
            ui.streak = Some(12);
        })?;
        touch(&mut host, "Stats", false)?;
        rendered_contrast(&host, "Personal bests")?;
        let gear = node(&host, "Settings")?.bounds;
        assert!(gear.width() >= 44. && gear.height() >= 44. && gear.min.y >= 47.);
        capture(&host, &format!("shell-01-stats-{tone}"))?;

        // Settings: fixed bar, membership first, real switches.
        touch(&mut host, "Settings", false)?;
        let back = node(&host, "Back")?.bounds;
        assert!(back.min.y >= 47., "nav bar under the status bar: {back:?}");
        node(&host, "Explore Tryit Plus")?;
        rendered_contrast(&host, "Explore Tryit Plus")?;
        assert_eq!(node(&host, "Haptics")?.role, SemanticRole::Switch);
        assert!(checked(&host, "Haptics")?);
        touch(&mut host, "Haptics", false)?;
        assert!(!checked(&host, "Haptics")?);
        touch(&mut host, "Haptics", false)?;
        assert!(checked(&host, "Haptics")?);
        assert!(!checked(&host, "Daily reminders")?);
        touch(&mut host, "繁體中文", false)?;
        node(&host, "觸感回饋")?;
        capture(&host, &format!("shell-02-settings-zh-hk-{tone}"))?;
        touch(&mut host, "English", false)?;
        capture(&host, &format!("shell-02-settings-top-{tone}"))?;
        scroll_by(&mut host, 4000.)?;
        reveal(&mut host, "Terms of Service")?;
        for label in ["Continue with Apple", "Continue with Google", "Send code"] {
            node(&host, label)?;
        }
        rendered_contrast(&host, "Continue with Apple")?;
        rendered_contrast(&host, "Continue with Google")?;
        // Content scrolls beneath the bar, never above it.
        let bar = node(&host, "Back")?.bounds;
        assert!(node(&host, "Terms of Service")?.bounds.min.y > bar.max.y);
        capture(&host, &format!("shell-03-settings-bottom-{tone}"))?;

        // Paywall: loading, then live prices with a selectable plan.
        scroll_by(&mut host, -4000.)?;
        touch(&mut host, "Explore Tryit Plus", false)?;
        node(&host, "Load store prices")?;
        native(&mut host, |ui| {
            ui.prices = [
                ("tryit_plus_monthly", "$4.99"),
                ("tryit_plus_annual", "$39.99"),
                ("tryit_family_monthly", "$7.99"),
                ("tryit_family_annual", "$59.99"),
                ("tryit_3day_pass", "$1.99"),
            ]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into();
        })?;
        assert_eq!(
            node(&host, "Plus · Annual · $39.99")?.pressed,
            Some(keel::ui::Checked::from_bool(true))
        );
        // Focused flow: no tab bar; the purchase CTA is pinned above the fold.
        assert!(node(&host, "Archive").is_err(), "tab bar shown on paywall");
        let cta = node(&host, "Sign in to buy or restore")?.bounds;
        assert!(
            cta.max.y <= 844. - 34.,
            "CTA under the home indicator: {cta:?}"
        );
        capture(&host, &format!("shell-04-paywall-{tone}"))?;
        reveal(&mut host, "Privacy Policy")?;
        touch(&mut host, "Sign in to buy or restore", false)?;

        // Account: signed out, then the OTP step, then signed in.
        node(&host, "Continue with Apple")?;
        capture(&host, &format!("shell-05-account-{tone}"))?;
        native(&mut host, |ui| ui.flow = true)?;
        node(&host, "Verify code")?;
        node(&host, "Six-digit code")?;
        capture(&host, &format!("shell-06-account-otp-{tone}"))?;
        native(&mut host, |ui| {
            ui.flow = false;
            ui.signed_in = true;
        })?;
        node(&host, "Signed in")?;
        assert!(node(&host, "Continue with Apple").is_err());
        capture(&host, &format!("shell-07-account-signed-in-{tone}"))?;

        // Delete: destructive confirmation, Cancel pops back to Account.
        touch(&mut host, "Delete Account", false)?;
        rendered_contrast(&host, "Permanently delete my account")?;
        assert!(node(&host, "Archive").is_err(), "tab bar shown on delete");
        node(&host, "Manage Subscription")?;
        capture(&host, &format!("shell-08-delete-{tone}"))?;
        reveal(&mut host, "Cancel")?;
        touch(&mut host, "Cancel", false)?;
        node(&host, "Signed in")?;

        // Back pops Account → Paywall (now signed in: plans + Restore).
        touch(&mut host, "Back", false)?;
        touch(&mut host, "Plus · Monthly · $4.99", false)?;
        assert_eq!(
            node(&host, "Plus · Monthly · $4.99")?.pressed,
            Some(keel::ui::Checked::from_bool(true))
        );
        // The pinned CTA tracks the selection without scrolling.
        let cta = node(&host, "Continue · Plus · Monthly · $4.99")?.bounds;
        assert!(cta.max.y <= 844. - 34.);
        node(&host, "Restore Purchases")?;
        capture(&host, &format!("shell-09-paywall-signed-in-{tone}"))?;
        scroll_by(&mut host, 4000.)?;
        node(&host, "Terms of Service")?;
        capture(&host, &format!("shell-09-paywall-checkout-{tone}"))?;
        native(&mut host, |ui| ui.entitled = true)?;
        scroll_by(&mut host, -4000.)?;
        capture(&host, &format!("shell-10-paywall-member-{tone}"))?;
        touch(&mut host, "Back", false)?;
        node(&host, "Tryit Plus · Active")?;
        capture(&host, &format!("shell-11-settings-member-{tone}"))?;
        touch(&mut host, "Back", false)?;
        node(&host, "Personal bests")?;
    }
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
