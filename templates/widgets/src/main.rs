//! {{name}}: a to-do list, laid out as the standard app window of the design system (docs/design-system.md,
//! section 9): a toolbar, the content, a status bar. Shows app menus, text input, toolbar buttons, a switch, a
//! list and a confirmation dialog.
#![no_std]
#![no_main]

use meosdk::prelude::*;

fn main(_args: Vec<String>) {
    let mut tasks: Vec<(String, bool)> = vec![(String::from("Try this app"), false)];
    let mut input = String::new();
    let mut selected: Option<usize> = None;
    let mut hide_done = false;
    let mut confirm_clear = false;
    let mut confirm_quit = false;
    let mut changed = false; // the list is not saved anywhere: ask before it is lost
    let mut first_frame = true;

    ui::run("{{name}}", 420, 340, |ui| {
        ui.reserve_bottom(ui::theme::STATUS_BAR_H); // room for the status bar at the end

        // Menus are declared first, every frame. The system adds "Close window" and "Quit" to "File", and the
        // "Window" and "Help" menus. A shortcut also chooses its item (docs/ui-guide.md, section 8).
        ui.menubar("{{name}}", &[
            Menu::new("File").item("Clear all", "Ctrl+Shift+K").enabled(!tasks.is_empty()),
            Menu::new("View").check("Hide finished", "Ctrl+H", hide_done),
        ]);
        if ui.menu_item("File/Clear all") {
            confirm_clear = true;
        }
        if ui.menu_item("View/Hide finished") {
            hide_done = !hide_done;
        }

        ui.intercept_close(true); // closing is decided below (docs/lifecycle.md)

        // The list shows a filtered view; `shown` maps its rows back to `tasks`.
        let shown: Vec<usize> = (0..tasks.len()).filter(|&i| !(hide_done && tasks[i].1)).collect();
        let marked = selected.and_then(|row| shown.get(row).copied());

        ui.toolbar(|ui| {
            let mut add = ui.tool_button("Add");
            if ui.tool_button_enabled("Done", marked.is_some()) {
                if let Some(i) = marked {
                    tasks[i].1 = true;
                    changed = true;
                }
            }
            if ui.tool_button_enabled("Clear", !tasks.is_empty()) {
                confirm_clear = true;
            }
            if first_frame {
                ui.autofocus(); // the next widget, the text input, gets the keyboard
                first_frame = false;
            }
            // Last in the toolbar: a stretching field takes all the width that is left.
            let (_, enter) = ui.text_input(&mut input);
            add |= enter;
            if add && !input.trim().is_empty() {
                tasks.push((String::from(input.trim()), false));
                println!("added: {}", input.trim());
                changed = true;
                input.clear();
            }
        });
        ui.toggle("Hide finished", &mut hide_done);

        let items: Vec<ListItem> = shown
            .iter()
            .filter(|&&i| i < tasks.len())
            .map(|&i| ListItem::new(Icon::Text, &tasks[i].0, if tasks[i].1 { "done" } else { "" }))
            .collect();
        if let ListEvent::Open(row) = ui.list(&items, &mut selected, FILL) {
            if let Some(&i) = shown.get(row) {
                tasks[i].1 = !tasks[i].1; // double click or Enter switches "done"
                changed = true;
            }
        }

        let open = tasks.iter().filter(|t| !t.1).count();
        ui.status_bar(&format!("{} open, {} finished", open, tasks.len() - open));

        // The close button, or the system logging out or shutting down.
        if ui.close_requested() {
            if changed && !tasks.is_empty() {
                ui.hold_close("The to-do list will be lost");
                confirm_quit = true;
                confirm_clear = false;
            } else {
                ui.close();
            }
        }
        if confirm_quit {
            match ui.dialog_danger("Quit and lose the list?", "The list is not saved.", &["Cancel", "Quit"]) {
                Some(1) => ui.close(),
                Some(_) => confirm_quit = false,
                None => {}
            }
        }

        // A dialog is called last in the frame, and only while it should show. A destructive one is
        // `dialog_danger`: the focus starts on Cancel.
        if confirm_clear {
            match ui.dialog_danger("Clear all tasks?", "This cannot be undone.", &["Cancel", "Clear"]) {
                Some(1) => {
                    tasks.clear();
                    selected = None;
                    confirm_clear = false;
                }
                Some(_) => confirm_clear = false,
                None => {}
            }
        }
    });
}

meosdk::app!(main);
