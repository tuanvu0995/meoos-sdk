//! {{name}}: a journal that keeps its lines in a file in the app's own data folder.
#![no_std]
#![no_main]

use meosdk::prelude::*;

/// The journal file: `<the app's data folder>/journal.txt`.
fn journal_path() -> Option<String> {
    app::data_dir().map(|dir| fs::join(&dir, "journal.txt"))
}

/// The lines of the journal; empty if there is no file yet.
fn load(path: &str) -> Vec<String> {
    fs::read_to_string(path).map(|text| text.lines().map(String::from).collect()).unwrap_or_default()
}

fn save(path: &str, lines: &[String]) -> Result<(), fs::Error> {
    let mut text = lines.join("\n");
    text.push('\n');
    // the old file or the new one, never half of one, and on the disk when this returns
    fs::save(path, text.as_bytes())
}

fn main(_args: Vec<String>) {
    let path = journal_path();
    let mut lines = path.as_deref().map(load).unwrap_or_default();
    let mut input = String::new();
    let mut selected: Option<usize> = None;
    let mut first_frame = true;
    let mut confirm_quit = false;
    let mut status = match &path {
        Some(p) => format!("{} lines in {}", lines.len(), p),
        None => String::from("No data folder: nothing will be saved"),
    };
    println!("{}", status);
    println!("home folder: {}", app::home_dir().unwrap_or_default());

    ui::run("{{name}}", 460, 380, |ui| {
        ui.reserve_bottom(28);
        ui.intercept_close(true); // closing is decided below (docs/lifecycle.md)
        ui.title("Journal");
        if first_frame {
            ui.autofocus(); // the next widget, the text input, gets the keyboard
            first_frame = false;
        }
        let (_, enter) = ui.text_input(&mut input); // takes the whole width
        ui.row(|ui| {
            if (ui.primary_button("Add line") || enter) && !input.trim().is_empty() {
                lines.push(String::from(input.trim()));
                input.clear();
                // Report every result of a file operation: never unwrap() what depends on the disk.
                status = match path.as_deref().map(|p| save(p, &lines)) {
                    Some(Ok(())) => format!("Saved {} lines", lines.len()),
                    Some(Err(e)) => format!("Could not save: {}", e.message()),
                    None => String::from("Not saved: no data folder"),
                };
                println!("{}", status);
            }
        });
        let items: Vec<ListItem> = lines.iter().map(|l| ListItem::new(Icon::Text, l, "")).collect();
        ui.list(&items, &mut selected, FILL);
        ui.status_bar(&status);

        // Added lines are on disk already; only a line still being typed would be lost.
        if ui.close_requested() {
            if input.trim().is_empty() {
                ui.close();
            } else {
                ui.hold_close("A line is typed but not added");
                confirm_quit = true;
            }
        }
        if confirm_quit {
            match ui.dialog("Quit and drop the line?", "The line you typed is not added.", &["Cancel", "Quit"]) {
                Some(1) => ui.close(),
                Some(_) => confirm_quit = false,
                None => {}
            }
        }
    });
}

meosdk::app!(main);
