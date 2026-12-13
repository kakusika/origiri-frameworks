# Popup-open pressed state (blocked on Slint `PopupWindow`)

Goal: keep trigger buttons (`DropdownButton`, `AdaptiveToggleGroup`, `MenuButton`,
`OverflowTabBar`, `SideTitleBar`) in their pressed appearance while their
`PopupWindow` is open, and reset back to normal as soon as the popup closes.

## Why it is blocked (Slint 1.19)
- `PopupWindow` has no `closed` callback or `visible`/`is-open` state.
- When the user dismisses the popup by clicking outside it, Slint closes the
  `PopupWindow` internally without notifying the parent component.
- Attempting to track `popup-open` via an internal `FocusScope`'s `has-focus`
  change leaves `popup-open` stuck `true` after outside clicks on Windows/desktop.

## When Slint adds a `closed` callback (or equivalent)
- [ ] Add `in property <bool> open: false;` -> `pressed: press.pressed || root.open;`
      (or `selected` / `open` state) on `PressableFace` (`crates/origiri/ui/assembly/pressable_face.slint`).
- [ ] Set `popup-open = true` on `popup.show()` and reset `popup-open = false` on
      `PopupWindow.closed` (and item pick) in:
  - `crates/origiri/ui/widgets/dropdown_button.slint`
  - `crates/origiri/ui/templates/adaptive_toggle_group.slint`
  - `crates/origiri/ui/widgets/menu_button.slint`
  - `crates/origiri/ui/widgets/overflow_tab_bar.slint`
  - `crates/origiri/ui/widgets/side_title_bar.slint`
