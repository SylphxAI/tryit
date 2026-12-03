use super::*;
use keel::app::{AppHostEvent, LaunchSpec, NativePaintHostSession, SemanticSource};
use keel::ui::{SemanticAction, SemanticActionRequest, SemanticNode};
use keel_app::HostDisplayMetrics;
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

fn session(theme: Theme) -> std::result::Result<NativePaintHostSession, Box<dyn Error>> {
    let app = LaunchSpec::new("Tryit")
        .with_config(crate::config())
        .try_launch(title_surface_with(
            false,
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

#[test]
fn native_390x844_3x_guest_journeys() -> Test {
    let mut host = session(Theme::Light)?;
    capture(&host, "01-today-light")?;
    assert!(node(&host, "Sign in").is_err());
    let tab = node(&host, "Archive")?;
    assert!(tab.bounds.height() >= 44. && tab.bounds.width() <= 390. && tab.bounds.max.y <= 810.);
    capture(&session(Theme::Dark)?, "02-today-dark")?;
    activate(&mut host, "Archive")?;
    node(&host, "The last 30 days")?;
    capture(&host, "03-archive")?;
    activate(&mut host, "Stats")?;
    node(&host, "Personal bests")?;
    capture(&host, "04-stats")?;
    activate(&mut host, "Today")?;
    activate(&mut host, "Five · Play · Spotlight")?;
    paint(&mut host)?;
    node(&host, "Offline")?;
    assert!(node(&host, "Your guess").is_err());
    assert!(node(&host, "Share result").is_err());
    capture(&host, "05-five-keyboard")?;
    let seed = puzzled_core::puzzle_play::application::practice::practice_internal_seed(
        Game::Five.slug(),
        i64::from(day().to_epoch_days()),
    );
    let (_, solution) =
        puzzled_core::puzzle_play::generate::generate_seeded(Game::Five.slug(), seed, None)?;
    for letter in solution["word"]
        .as_str()
        .ok_or("fixture word")?
        .to_ascii_uppercase()
        .chars()
    {
        activate(&mut host, &letter.to_string())?;
    }
    activate(&mut host, "Enter")?;
    node(&host, "Nicely solved.")?;
    node(&host, "Next daily puzzle →")?;
    capture(&host, "09-win-sheet")?;
    activate(&mut host, "Back to puzzles")?;
    activate(&mut host, "Numbers")?;
    activate(&mut host, "Sudoku · Play")?;
    paint(&mut host)?;
    node(&host, "Notes")?;
    node(&host, "1")?;
    capture(&host, "06-sudoku")?;
    activate(&mut host, "Back to puzzles")?;
    activate(&mut host, "Spatial")?;
    activate(&mut host, "Block Slide · Play")?;
    paint(&mut host)?;
    node(&host, "Offline")?;
    capture(&host, "07-block-slide")?;
    activate(&mut host, "Back to puzzles")?;
    activate(&mut host, "Logic")?;
    activate(&mut host, "Word Groups · Play")?;
    paint(&mut host)?;
    node(&host, "Check group")?;
    capture(&host, "08-word-groups")?;
    Ok(())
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
