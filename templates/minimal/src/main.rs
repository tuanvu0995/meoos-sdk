//! {{name}}: a window with a greeting and a button.
#![no_std]
#![no_main]

use meosdk::prelude::*;

// Closing the window, logging out and shutting down end this app at once: it has nothing to save. An app with
// unsaved work takes over with `ui.intercept_close(true)` and `ui.close_requested()` (docs/lifecycle.md).
fn main(_args: Vec<String>) {
    let mut clicks = 0;
    ui::run("{{name}}", 320, 200, |ui| {
        ui.title("Hello!");
        ui.label("This is {{name}}.");
        ui.row(|ui| {
            if ui.primary_button("Click me") {
                clicks += 1;
                println!("clicked {} times", clicks);
            }
        });
        ui.muted(&format!("Clicked {} times", clicks));
    });
}

meosdk::app!(main);
