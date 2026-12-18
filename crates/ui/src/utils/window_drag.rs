use std::{cell::Cell, rc::Rc};

use gpui::{MouseButton, WindowControlArea};

use crate::prelude::*;

/// Per-view drag state for initiating native window moves from custom top-edge surfaces
/// (such as tab bars, sidebar headers, and compact dock headers) without breaking clicks
/// or double-clicks.
#[derive(Clone, Default)]
pub struct WindowDragState(Rc<Cell<bool>>);

/// Attaches native window-drag and optional macOS titlebar double-click handlers to an element.
pub fn apply_window_drag_handlers<E>(
    element: E,
    state: &WindowDragState,
    handle_double_click: bool,
) -> E
where
    E: StatefulInteractiveElement + Styled + FluentBuilder,
{
    let down_state = state.0.clone();
    let up_state = state.0.clone();
    let up_out_state = state.0.clone();
    let down_out_state = state.0.clone();
    let move_state = state.0.clone();

    element
        // On Windows, `WindowControlArea::Drag` (`HTCAPTION`) causes `DefWindowProcW` to consume
        // double-clicks for window maximize instead of firing element `on_click` handlers.
        .when(
            handle_double_click || !cfg!(target_os = "windows"),
            |this| this.window_control_area(WindowControlArea::Drag),
        )
        .on_mouse_down_out(move |_, _, _| {
            down_out_state.set(false);
        })
        .on_mouse_up(MouseButton::Left, move |_, _, _| {
            up_state.set(false);
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, _| {
            up_out_state.set(false);
        })
        .on_mouse_down(MouseButton::Left, move |_, _, _| {
            down_state.set(true);
        })
        .on_mouse_move(move |event, window, _| {
            if event.pressed_button == Some(MouseButton::Left) {
                if move_state.replace(false) {
                    window.start_window_move();
                }
            } else {
                move_state.set(false);
            }
        })
        .when(handle_double_click && cfg!(target_os = "macos"), |this| {
            this.on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
        })
}
