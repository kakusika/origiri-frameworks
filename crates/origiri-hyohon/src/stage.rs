//! The stage a specimen is shown on: one instance in one headless window.

use std::rc::Rc;

use slint::platform::{WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalSize};
use slint_interpreter::{ComponentInstance, Value};

use crate::element::{self, ElementSnapshot};
use crate::frame::Pixels;
use crate::internals;
use crate::platform::{self, HeadlessWindow};

/// Clock step and pass count used to let bindings, timers and animations
/// converge before a frame is captured.
const SETTLE_STEP_MS: u64 = 500;
const SETTLE_PASSES: usize = 3;

/// A shown specimen instance plus its window.
///
/// Conditions configure it in two phases: [`Condition::prepare`] runs before
/// the window is shown (globals, args, size, scale), [`Condition::act`] runs
/// after layout (pointer and keyboard events).
///
/// [`Condition::prepare`]: crate::Condition::prepare
/// [`Condition::act`]: crate::Condition::act
pub struct Stage {
    specimen: String,
    instance: ComponentInstance,
    window: Rc<HeadlessWindow>,
    width: Option<f32>,
    height: Option<f32>,
    scale: f32,
}

impl Stage {
    pub(crate) fn new(instance: ComponentInstance) -> Result<Self, String> {
        // Accessing the window forces the adapter to be created.
        let _ = instance.window();
        let window = platform::take_created_window()
            .ok_or("specimen instance did not create a hyohon window")?;
        Ok(Self {
            specimen: instance.definition().name().to_string(),
            instance,
            window,
            width: None,
            height: None,
            scale: 1.0,
        })
    }

    /// The specimen's name (its component name).
    pub fn specimen(&self) -> &str {
        &self.specimen
    }

    /// The interpreter instance (for args, callbacks, and globals).
    pub fn instance(&self) -> &ComponentInstance {
        &self.instance
    }

    /// The Slint window (for dispatching events).
    pub fn window(&self) -> &slint::Window {
        self.instance.window()
    }

    /// Overrides the window width; the height stays natural unless set.
    pub fn set_width(&mut self, width: f32) {
        self.width = Some(width);
    }

    /// Overrides the window height; the width stays natural unless set.
    pub fn set_height(&mut self, height: f32) {
        self.height = Some(height);
    }

    pub fn set_scale_factor(&mut self, scale: f32) {
        self.scale = scale;
    }

    pub fn scale_factor(&self) -> f32 {
        self.scale
    }

    /// Sets a root property (an arg) of the specimen.
    pub fn set_arg(&self, name: &str, value: Value) -> Result<(), String> {
        self.instance
            .set_property(name, value)
            .map_err(|e| format!("cannot set arg `{name}`: {e}"))
    }

    /// Sets a property of an exported global. The specimen file must export
    /// the global (`export { Tokens } from "...";`) for this to reach it.
    pub fn set_global(&self, global: &str, property: &str, value: Value) -> Result<(), String> {
        self.instance.set_global_property(global, property, value).map_err(|e| {
            format!(
                "cannot set `{global}.{property}`: {e} (does the specimen file export `{global}`?)"
            )
        })
    }

    /// The size the content asks for: its preferred size within its min
    /// and max, as Slint last reported it to the window.
    pub fn natural_size(&self) -> LogicalSize {
        self.window.natural_size()
    }

    /// The window's logical size.
    pub fn size(&self) -> LogicalSize {
        self.window.window().size().to_logical(self.scale)
    }

    /// Advances the deterministic clock by `ms` and runs due timers and
    /// animations.
    pub fn advance(&self, ms: u64) {
        platform::advance(ms);
    }

    /// Shows the window at its resolved size. Called by the runner between
    /// the `prepare` and `act` phases.
    pub(crate) fn show(&self) -> Result<(), String> {
        present(&self.window, self.scale, self.width, self.height, || {
            self.instance.show()
        })
    }

    /// Grows the window's height to what the content now needs, keeping its
    /// width: an edge value lands in a fixed-width slot whose height follows
    /// the content (wrapping text gets taller, it does not overflow).
    pub(crate) fn grow_height_to_content(&self) {
        let size = self.size();
        let needed = internals::content_min_height(self.window());
        if needed > size.height + 0.5 {
            self.window.resize(LogicalSize::new(size.width, needed));
        }
    }

    pub(crate) fn hide(&self) {
        let _ = self.instance.hide();
    }

    /// Lets the scene settle, then renders it.
    pub fn render(&self) -> Pixels {
        render_settled(&self.window)
    }

    /// The keyboard focus order: labels of the elements Tab visits, in
    /// order, until focus cycles (at most `max` presses). Runs on a fresh
    /// instance at this stage's size, so this stage is left untouched.
    pub fn focus_order(&self, max: usize) -> Result<Vec<String>, String> {
        let instance = self
            .instance
            .definition()
            .create()
            .map_err(|e| format!("cannot instantiate for focus order: {e}"))?;
        let _ = instance.window();
        let window = platform::take_created_window()
            .ok_or("focus-order instance did not create a hyohon window")?;
        let size = self.size();
        present(
            &window,
            self.scale,
            Some(size.width),
            Some(size.height),
            || instance.show(),
        )?;
        let tab: slint::SharedString = slint::platform::Key::Tab.into();
        let mut order: Vec<String> = Vec::new();
        for _ in 0..max {
            instance
                .window()
                .dispatch_event(WindowEvent::KeyPressed { text: tab.clone() });
            instance
                .window()
                .dispatch_event(WindowEvent::KeyReleased { text: tab.clone() });
            settle();
            let elements = element::snapshot(&instance);
            let Some(focused) = elements.iter().find(|e| e.focused) else {
                break;
            };
            if order.contains(&focused.label) {
                break;
            }
            order.push(focused.label.clone());
        }
        let _ = instance.hide();
        Ok(order)
    }

    /// Snapshots every visible element of the scene.
    pub fn elements(&self) -> Vec<ElementSnapshot> {
        element::snapshot(&self.instance)
    }
}

/// Shows a window at its natural size (overridden per axis), the way a real
/// backend sizes a new window, then lets it settle.
pub(crate) fn present(
    window: &HeadlessWindow,
    scale: f32,
    width: Option<f32>,
    height: Option<f32>,
    show: impl FnOnce() -> Result<(), slint::PlatformError>,
) -> Result<(), String> {
    window
        .window()
        .dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
    show().map_err(|e| format!("cannot show specimen: {e}"))?;
    let natural = window.natural_size();
    window.resize(LogicalSize::new(
        width.unwrap_or(natural.width),
        height.unwrap_or(natural.height),
    ));
    settle();
    Ok(())
}

pub(crate) fn render_settled(window: &HeadlessWindow) -> Pixels {
    settle();
    let (width, height, data) = window.render();
    Pixels {
        width,
        height,
        data,
    }
}

fn settle() {
    for _ in 0..SETTLE_PASSES {
        platform::advance(SETTLE_STEP_MS);
    }
}
