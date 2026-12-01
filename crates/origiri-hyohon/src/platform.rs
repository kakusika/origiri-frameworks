//! Headless Slint platform: a software-rendered window that also records the
//! layout constraints Slint reports, so a specimen can be shown at its
//! natural (preferred) size the way a real windowing backend would.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use slint::platform::software_renderer::{RepaintBufferType, SoftwareRenderer};
use slint::platform::{LayoutConstraints, Renderer, WindowAdapter, WindowEvent, WindowProperties};
use slint::{LogicalSize, PhysicalSize, Rgb8Pixel, Window, WindowSize};

thread_local! {
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
    static CLOCK_MS: Cell<u64> = const { Cell::new(0) };
    static LAST_CREATED: RefCell<Option<Rc<HeadlessWindow>>> = const { RefCell::new(None) };
}

/// Installs the headless platform on the calling thread.
///
/// Fails when a different Slint platform already owns this thread: hyohon
/// needs its own window adapter, so run it from a dedicated test binary.
pub(crate) fn install() -> Result<(), String> {
    if INSTALLED.with(Cell::get) {
        return Ok(());
    }
    slint::platform::set_platform(Box::new(HeadlessPlatform)).map_err(|e| {
        format!(
            "cannot install the hyohon platform ({e}); another Slint platform already \
             owns this thread -- run hyohon from its own test binary"
        )
    })?;
    INSTALLED.with(|c| c.set(true));
    Ok(())
}

/// Returns the window adapter created most recently on this thread.
pub(crate) fn take_created_window() -> Option<Rc<HeadlessWindow>> {
    LAST_CREATED.with(|c| c.borrow_mut().take())
}

/// Advances the deterministic clock and runs due timers and animations.
pub(crate) fn advance(ms: u64) {
    CLOCK_MS.with(|c| c.set(c.get().saturating_add(ms)));
    slint::platform::update_timers_and_animations();
}

struct HeadlessPlatform;

impl slint::platform::Platform for HeadlessPlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = HeadlessWindow::new();
        LAST_CREATED.with(|c| *c.borrow_mut() = Some(window.clone()));
        Ok(window)
    }

    fn duration_since_start(&self) -> core::time::Duration {
        core::time::Duration::from_millis(CLOCK_MS.with(Cell::get))
    }

    /// No blinking: a focused text cursor is always drawn, so frames do not
    /// depend on where the clock lands in the blink cycle.
    fn cursor_flash_cycle(&self) -> core::time::Duration {
        core::time::Duration::ZERO
    }
}

pub(crate) struct HeadlessWindow {
    window: Window,
    renderer: SoftwareRenderer,
    size: Cell<PhysicalSize>,
    constraints: Cell<Option<LayoutConstraints>>,
}

impl HeadlessWindow {
    fn new() -> Rc<Self> {
        Rc::new_cyclic(|weak: &Weak<Self>| Self {
            window: Window::new(weak.clone()),
            renderer: SoftwareRenderer::new_with_repaint_buffer_type(RepaintBufferType::NewBuffer),
            size: Cell::new(PhysicalSize::default()),
            constraints: Cell::new(None),
        })
    }

    /// The preferred size clamped to the min/max constraints, as last
    /// reported by Slint (on `show()`).
    pub(crate) fn natural_size(&self) -> LogicalSize {
        let Some(c) = self.constraints.get() else {
            return LogicalSize::new(0.0, 0.0);
        };
        let mut w = c.preferred.width;
        let mut h = c.preferred.height;
        if let Some(min) = c.min {
            w = w.max(min.width);
            h = h.max(min.height);
        }
        if let Some(max) = c.max {
            w = w.min(max.width);
            h = h.min(max.height);
        }
        LogicalSize::new(w, h)
    }

    /// Resizes to at least `size`: the physical size is rounded *up*, so the
    /// content it was measured from always fits (Slint's own logical to
    /// physical conversion truncates, which loses up to a pixel at
    /// fractional scale factors).
    pub(crate) fn resize(&self, size: LogicalSize) {
        let scale = self.window.scale_factor();
        let physical = PhysicalSize::new(
            (size.width * scale).ceil() as u32,
            (size.height * scale).ceil() as u32,
        );
        WindowAdapter::set_size(self, WindowSize::Physical(physical));
    }

    /// Renders the full window into a fresh RGB buffer.
    pub(crate) fn render(&self) -> (u32, u32, Vec<Rgb8Pixel>) {
        let size = self.size.get();
        let mut buffer = vec![Rgb8Pixel::new(0, 0, 0); size.width as usize * size.height as usize];
        if !buffer.is_empty() {
            self.renderer.render(&mut buffer, size.width as usize);
        }
        (size.width, size.height, buffer)
    }
}

impl WindowAdapter for HeadlessWindow {
    fn window(&self) -> &Window {
        &self.window
    }

    fn renderer(&self) -> &dyn Renderer {
        &self.renderer
    }

    fn size(&self) -> PhysicalSize {
        self.size.get()
    }

    fn set_size(&self, size: WindowSize) {
        let scale = self.window.scale_factor();
        self.size.set(size.to_physical(scale));
        self.window.dispatch_event(WindowEvent::Resized {
            size: size.to_logical(scale),
        });
    }

    fn request_redraw(&self) {}

    fn update_window_properties(&self, properties: WindowProperties<'_>) {
        self.constraints.set(Some(properties.layout_constraints()));
    }
}
