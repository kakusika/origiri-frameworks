use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::Path;
use std::rc::Rc;

use slint::platform::WindowAdapter;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel};

use crate::{AppWindow, gallery};

const DESKTOP_WIDTH: u32 = 1040;
const DESKTOP_HEIGHT: u32 = 760;
const NARROW_WIDTH: u32 = 640;
const NARROW_HEIGHT: u32 = 760;

const TABS: &[(i32, &str)] = &[
    (0, "widgets"),
    (1, "regions"),
    (2, "pane"),
    (3, "foundation"),
    (4, "viewport"),
    (5, "mobile"),
    (6, "settings"),
    (7, "keyboard"),
];

const NARROW_TABS: &[(i32, &str)] = &[
    (0, "widgets"),
    (1, "regions"),
    (5, "mobile"),
    (7, "keyboard"),
];

thread_local! {
    static THREAD_WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
    static THREAD_CLOCK_MS: Cell<u64> = const { Cell::new(0) };
}

struct SoftwarePlatform;

impl slint::platform::Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = THREAD_WINDOW.with(|cell| {
            cell.borrow().clone().unwrap_or_else(|| {
                let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
                *cell.borrow_mut() = Some(w.clone());
                w
            })
        });
        Ok(window)
    }

    fn duration_since_start(&self) -> core::time::Duration {
        core::time::Duration::from_millis(THREAD_CLOCK_MS.with(|c| c.get()))
    }
}

/// Initializes Slint's thread-local platform with a headless [`MinimalSoftwareWindow`]
/// and returns a fresh window for the calling thread.
///
/// Safe to call multiple times across parallel or sequential `#[test]` functions:
/// if the calling thread already has `SoftwarePlatform` installed, `AlreadySet`
/// is ignored and a fresh `MinimalSoftwareWindow` is bound for the next component.
pub fn init_software_platform()
-> Result<Rc<MinimalSoftwareWindow>, slint::platform::SetPlatformError> {
    let _ = slint::platform::set_platform(Box::new(SoftwarePlatform));
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    THREAD_WINDOW.with(|cell| {
        *cell.borrow_mut() = Some(window.clone());
    });
    Ok(window)
}

/// Renders all gallery tabs in dark/light desktop and narrow widths to PNG
/// files inside `out_dir` without requiring a display server.
pub fn run(out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(out_dir)?;

    let window = init_software_platform()?;

    let app = AppWindow::new()?;
    let _ctx = gallery::setup_app(&app);
    app.show()?;

    // Render all 7 tabs in dark and light variants at desktop width.
    for &(tab_index, slug) in TABS {
        app.set_current_tab(tab_index);

        app.invoke_set_variant("dark".into());
        let dark_path = out_dir.join(format!("{tab_index:02}-{slug}-dark.png"));
        render_snapshot(&window, DESKTOP_WIDTH, DESKTOP_HEIGHT, &dark_path)?;

        app.invoke_set_variant("light".into());
        let light_path = out_dir.join(format!("{tab_index:02}-{slug}-light.png"));
        render_snapshot(&window, DESKTOP_WIDTH, DESKTOP_HEIGHT, &light_path)?;
    }

    // Render narrow-width checks in dark mode.
    app.invoke_set_variant("dark".into());
    for &(tab_index, slug) in NARROW_TABS {
        app.set_current_tab(tab_index);
        let narrow_path = out_dir.join(format!("{tab_index:02}-{slug}-dark-narrow.png"));
        render_snapshot(&window, NARROW_WIDTH, NARROW_HEIGHT, &narrow_path)?;
    }

    Ok(())
}

/// Resizes `window` to `width` x `height`, runs multiple settle passes so
/// layout bindings and animations converge, and returns the rendered RGB buffer.
pub fn render_settled_frame(
    window: &MinimalSoftwareWindow,
    width: u32,
    height: u32,
) -> Vec<Rgb8Pixel> {
    window.set_size(PhysicalSize::new(width, height));

    let pixel_count = (width as usize) * (height as usize);
    let mut buffer = vec![Rgb8Pixel::new(0, 0, 0); pixel_count];

    // Run multiple settle passes with deterministic clock steps so layout
    // bindings, `relayout` callbacks, and animations settle completely.
    for _ in 0..3 {
        THREAD_CLOCK_MS.with(|c| c.set(c.get().saturating_add(500)));
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(&mut buffer, width as usize);
        });
    }

    buffer
}

fn render_snapshot(
    window: &MinimalSoftwareWindow,
    width: u32,
    height: u32,
    out_path: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let buffer = render_settled_frame(window, width, height);
    write_png(out_path, width, height, &buffer)?;
    println!("Wrote {}", out_path.display());
    Ok(())
}

fn write_png(
    path: &Path,
    width: u32,
    height: u32,
    pixels: &[Rgb8Pixel],
) -> Result<(), Box<dyn std::error::Error>> {
    let file = File::create(path)?;
    let writer = BufWriter::new(file);

    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut png_writer = encoder.write_header()?;

    let mut raw = Vec::with_capacity(pixels.len() * 3);
    for px in pixels {
        raw.push(px.r);
        raw.push(px.g);
        raw.push(px.b);
    }
    png_writer.write_image_data(&raw)?;
    Ok(())
}

/// Summary of pixel differences between two rendered frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotDiff {
    pub total_pixels: usize,
    pub diff_pixels: usize,
    pub max_channel_diff: u8,
}

/// Reads an 8-bit RGB PNG file from `path` into `(width, height, pixels)`.
pub fn read_png(path: &Path) -> Result<(u32, u32, Vec<Rgb8Pixel>), Box<dyn std::error::Error>> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    let mut decoder = png::Decoder::new(reader);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut png_reader = decoder.read_info()?;
    let mut buf = vec![
        0;
        png_reader
            .output_buffer_size()
            .ok_or("missing PNG buffer size")?
    ];
    let info = png_reader.next_frame(&mut buf)?;
    let bytes = &buf[..info.buffer_size()];

    let stride = match info.color_type {
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        other => return Err(format!("unsupported PNG color type: {other:?}").into()),
    };
    let pixels = bytes
        .chunks_exact(stride)
        .map(|c| Rgb8Pixel::new(c[0], c[1], c[2]))
        .collect();
    Ok((info.width, info.height, pixels))
}

/// Compares two equal-length pixel buffers and returns the difference summary.
pub fn compare_buffers(actual: &[Rgb8Pixel], expected: &[Rgb8Pixel]) -> SnapshotDiff {
    assert_eq!(
        actual.len(),
        expected.len(),
        "pixel buffer lengths must match ({} vs {})",
        actual.len(),
        expected.len()
    );
    let mut diff_pixels = 0usize;
    let mut max_channel_diff = 0u8;
    for (a, e) in actual.iter().zip(expected.iter()) {
        let dr = a.r.abs_diff(e.r);
        let dg = a.g.abs_diff(e.g);
        let db = a.b.abs_diff(e.b);
        let max_c = dr.max(dg).max(db);
        if max_c > 0 {
            diff_pixels += 1;
            max_channel_diff = max_channel_diff.max(max_c);
        }
    }
    SnapshotDiff {
        total_pixels: actual.len(),
        diff_pixels,
        max_channel_diff,
    }
}

/// Renders all gallery tabs and either updates golden PNGs in `golden_dir`
/// (when `update` is `true`) or verifies 0-pixel diff against existing PNGs.
///
/// If `update` is `false` and `golden_dir` does not exist yet or contains no
/// `.png` files, verification is skipped cleanly so pre-baseline test runs pass.
pub fn verify_snapshots(golden_dir: &Path, update: bool) -> Result<(), Box<dyn std::error::Error>> {
    if update {
        return run(golden_dir);
    }

    if !golden_dir.is_dir() {
        eprintln!(
            "VRT: golden snapshot directory {} not found; skipping comparison (run `just update-snapshots` to initialize).",
            golden_dir.display()
        );
        return Ok(());
    }

    let has_png = fs::read_dir(golden_dir)?
        .filter_map(Result::ok)
        .any(|e| e.path().extension().and_then(|s| s.to_str()) == Some("png"));
    if !has_png {
        eprintln!(
            "VRT: no golden PNGs in {}; skipping comparison (run `just update-snapshots` to initialize).",
            golden_dir.display()
        );
        return Ok(());
    }

    let window = init_software_platform()?;
    let app = AppWindow::new()?;
    let _ctx = gallery::setup_app(&app);
    app.show()?;

    let mut mismatches = Vec::new();
    let mut check_frame =
        |name: String, width: u32, height: u32| -> Result<(), Box<dyn std::error::Error>> {
            let actual = render_settled_frame(&window, width, height);
            let golden_path = golden_dir.join(&name);
            if !golden_path.exists() {
                mismatches.push(format!("{name}: missing golden snapshot"));
                return Ok(());
            }
            let (gw, gh, expected) = read_png(&golden_path)?;
            if gw != width || gh != height {
                mismatches.push(format!(
                    "{name}: dimension mismatch (actual {width}x{height} vs golden {gw}x{gh})"
                ));
                return Ok(());
            }
            let diff = compare_buffers(&actual, &expected);
            if diff.diff_pixels > 0 {
                mismatches.push(format!(
                    "{name}: {}/{} pixels differ (max channel delta = {})",
                    diff.diff_pixels, diff.total_pixels, diff.max_channel_diff
                ));
            }
            Ok(())
        };

    for &(tab_index, slug) in TABS {
        app.set_current_tab(tab_index);

        app.invoke_set_variant("dark".into());
        check_frame(
            format!("{tab_index:02}-{slug}-dark.png"),
            DESKTOP_WIDTH,
            DESKTOP_HEIGHT,
        )?;

        app.invoke_set_variant("light".into());
        check_frame(
            format!("{tab_index:02}-{slug}-light.png"),
            DESKTOP_WIDTH,
            DESKTOP_HEIGHT,
        )?;
    }

    app.invoke_set_variant("dark".into());
    for &(tab_index, slug) in NARROW_TABS {
        app.set_current_tab(tab_index);
        check_frame(
            format!("{tab_index:02}-{slug}-dark-narrow.png"),
            NARROW_WIDTH,
            NARROW_HEIGHT,
        )?;
    }

    if !mismatches.is_empty() {
        return Err(format!("Golden snapshot mismatches:\n{}", mismatches.join("\n")).into());
    }
    Ok(())
}
