use gpui::{Pixels, Point, Window, point, px};

pub const MACOS_SDK_26_OR_LATER: bool = cfg!(macos_sdk_26_or_later);

// Use pixels here instead of a rem-based size because the macOS traffic
// lights are a static size, and don't scale with the rest of the UI.
//
// Magic number: There is one extra pixel of padding on the left side due to
// the 1px border around the window on macOS apps.
pub const TRAFFIC_LIGHT_PADDING: f32 = if MACOS_SDK_26_OR_LATER { 78. } else { 71. };

pub const DEFAULT_TRAFFIC_LIGHT_POSITION_X: f32 = 9.0;
const STANDARD_MACOS_TRAFFIC_LIGHT_BUTTON_HEIGHT: f32 = 16.0;

/// Computes the macOS traffic light origin vertically centered inside the standard title bar.
pub fn traffic_light_position_for_title_bar_height(title_bar_height: Pixels) -> Point<Pixels> {
    let y = ((title_bar_height - px(STANDARD_MACOS_TRAFFIC_LIGHT_BUTTON_HEIGHT)) / 2.0).max(px(6.));
    point(px(DEFAULT_TRAFFIC_LIGHT_POSITION_X), y)
}

/// Computes the macOS traffic light origin vertically centered inside a compact top row
/// (e.g. TabBar, Left Dock header, or Sidebar header) when the title bar is hidden.
///
/// Accounts for the 1px top border/margin that aligns the top row with the workspace frame.
pub fn traffic_light_position_for_compact_bar_height(bar_height: Pixels) -> Point<Pixels> {
    let y =
        ((bar_height - px(STANDARD_MACOS_TRAFFIC_LIGHT_BUTTON_HEIGHT)) / 2.0 + px(1.)).max(px(6.));
    point(px(DEFAULT_TRAFFIC_LIGHT_POSITION_X), y)
}

/// Returns the platform-appropriate title bar height.
///
/// On Windows, this returns a fixed height of 32px.
/// On other platforms, it scales with the window's rem size (1.75x) with a minimum of 34px.
#[cfg(not(target_os = "windows"))]
pub fn platform_title_bar_height(window: &Window) -> Pixels {
    (1.75 * window.rem_size()).max(px(34.))
}

#[cfg(target_os = "windows")]
pub fn platform_title_bar_height(_window: &Window) -> Pixels {
    // todo(windows) instead of hard coded size report the actual size to the Windows platform API
    px(32.)
}
