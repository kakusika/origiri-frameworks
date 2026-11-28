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
];

const NARROW_TABS: &[(i32, &str)] = &[(0, "widgets"), (1, "regions"), (5, "mobile")];

struct SoftwarePlatform {
    window: Rc<MinimalSoftwareWindow>,
}

impl slint::platform::Platform for SoftwarePlatform {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
}

/// Initializes Slint's global platform with a headless [`MinimalSoftwareWindow`]
/// and returns it for offscreen rendering.
pub fn init_software_platform() -> Result<Rc<MinimalSoftwareWindow>, slint::platform::SetPlatformError> {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SoftwarePlatform {
        window: window.clone(),
    }))?;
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

    // Run multiple settle passes so layout bindings, `relayout` callbacks,
    // and animations settle before the final frame is captured.
    for _ in 0..3 {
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
