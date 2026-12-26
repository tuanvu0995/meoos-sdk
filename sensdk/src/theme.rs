//! The system's theme: dark or light, and the accent color the user chose. The user changes both in System
//! Settings while apps run.
//!
//! Widgets of [`crate::ui`] follow by themselves. An app that draws with [`crate::gfx`] takes its colors from
//! [`crate::ui::theme`] (`bg()`, `surface()`, `text2()`, ...) **in every frame** and never keeps a color from an
//! earlier one; it needs these two functions only where it picks something the tokens do not cover, such as
//! one of two pictures. Every app may read them, without a permission.

use senkit::theme;

/// Is the system in dark mode? Current at every call, inside `ui::run` or not.
pub fn is_dark() -> bool {
    theme::refresh();
    theme::is_dark()
}

/// The accent color, as `0xAARRGGBB`: what selections and default buttons are drawn in. Current at every call.
pub fn accent() -> u32 {
    theme::refresh();
    theme::accent()
}
