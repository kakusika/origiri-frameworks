//! Interaction states as conditions, meant to be used as probes
//! (`Hyohon::probes(Interaction::all())`).

use slint::LogicalPosition;
use slint::platform::{Key, PointerEventButton, WindowEvent};

use crate::condition::Condition;
use crate::element::{ElementSnapshot, FOCUSABLE_TYPES, POINTER_TYPES};
use crate::stage::Stage;

/// A user interaction applied after layout.
///
/// - `Hover` / `Pressed` target the first visible pointer-reactive element
///   (`TouchArea`) and do not apply to specimens without one.
/// - `Focused` presses Tab once, the way a keyboard user enters the widget;
///   it does not apply to specimens without a focusable element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interaction {
    Hover,
    Pressed,
    Focused,
}

impl Interaction {
    pub fn all() -> [Interaction; 3] {
        [
            Interaction::Hover,
            Interaction::Pressed,
            Interaction::Focused,
        ]
    }

    fn pointer_target(stage: &Stage) -> Option<ElementSnapshot> {
        stage
            .elements()
            .into_iter()
            .find(|e| !e.is_empty() && POINTER_TYPES.iter().any(|t| e.is_a(t)))
    }

    fn has_focusable(stage: &Stage) -> bool {
        stage
            .elements()
            .iter()
            .any(|e| !e.is_empty() && FOCUSABLE_TYPES.iter().any(|t| e.is_a(t)))
    }
}

impl Condition for Interaction {
    fn label(&self) -> String {
        match self {
            Interaction::Hover => "hover",
            Interaction::Pressed => "pressed",
            Interaction::Focused => "focus",
        }
        .to_string()
    }

    fn applies(&self, stage: &Stage) -> bool {
        match self {
            Interaction::Hover | Interaction::Pressed => Self::pointer_target(stage).is_some(),
            Interaction::Focused => Self::has_focusable(stage),
        }
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        let window = stage.window();
        match self {
            Interaction::Hover | Interaction::Pressed => {
                let target =
                    Self::pointer_target(stage).ok_or("no pointer target to interact with")?;
                let (x, y) = target.center();
                let position = LogicalPosition::new(x, y);
                window.dispatch_event(WindowEvent::PointerMoved { position });
                if *self == Interaction::Pressed {
                    window.dispatch_event(WindowEvent::PointerPressed {
                        position,
                        button: PointerEventButton::Left,
                    });
                }
            }
            Interaction::Focused => {
                let tab: slint::SharedString = Key::Tab.into();
                window.dispatch_event(WindowEvent::KeyPressed { text: tab.clone() });
                window.dispatch_event(WindowEvent::KeyReleased { text: tab });
            }
        }
        Ok(())
    }
}
