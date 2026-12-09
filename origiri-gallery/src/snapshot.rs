use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::io::BufWriter;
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

/// One frame of the gallery snapshot set.
pub struct SnapshotFrame {
    /// File name the frame is stored under, e.g. `03-foundation-dark.png`.
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<Rgb8Pixel>,
}

/// Renders the snapshot set -- every tab in dark and light at desktop width,
/// plus narrow-width checks in dark -- without a display server, handing
/// each frame to `each` as it is rendered.
pub fn render_all(
    mut each: impl FnMut(SnapshotFrame) -> Result<(), Box<dyn std::error::Error>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let window = init_software_platform()?;

    let app = AppWindow::new()?;
    let _ctx = gallery::setup_app(&app);
    app.show()?;

    let mut frame = |name: String, width: u32, height: u32| {
        let pixels = render_settled_frame(&window, width, height);
        each(SnapshotFrame {
            name,
            width,
            height,
            pixels,
        })
    };

    for &(tab_index, slug) in TABS {
        app.set_current_tab(tab_index);

        app.invoke_set_variant("dark".into());
        frame(
            format!("{tab_index:02}-{slug}-dark.png"),
            DESKTOP_WIDTH,
            DESKTOP_HEIGHT,
        )?;

        app.invoke_set_variant("light".into());
        frame(
            format!("{tab_index:02}-{slug}-light.png"),
            DESKTOP_WIDTH,
            DESKTOP_HEIGHT,
        )?;
    }

    app.invoke_set_variant("dark".into());
    for &(tab_index, slug) in NARROW_TABS {
        app.set_current_tab(tab_index);
        frame(
            format!("{tab_index:02}-{slug}-dark-narrow.png"),
            NARROW_WIDTH,
            NARROW_HEIGHT,
        )?;
    }

    Ok(())
}

/// Writes the snapshot set as PNG files into `out_dir` (`--snapshot`).
pub fn run(out_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(out_dir)?;
    render_all(|frame| {
        let path = out_dir.join(&frame.name);
        write_png(&path, frame.width, frame.height, &frame.pixels)?;
        println!("Wrote {}", path.display());
        Ok(())
    })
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
