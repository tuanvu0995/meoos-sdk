# Your first SenOS app

A tip calculator in about 50 lines: a text input, buttons, a result, a value that is remembered. You need the setup of
[sdk.md](sdk.md) (`senapp doctor` prints `ready`). Every step works the same for a person at a terminal and
for an AI agent; an agent adds `--json` to read the answers.

## 1. Create the app

```sh
senapp new tip-calc --name "Tip Calculator"
cd tip-calc
```

This creates `package.conf` (the manifest), `Cargo.toml`, `src/main.rs` and `AGENTS.md`. The id of the app is
`tip-calc`: the command that starts it and the name of its folders on the system.

## 2. Run it and look at it

```sh
senapp run
senapp screenshot -o shot.png
```

`run` builds the app, starts SenOS in a virtual machine without a window, installs the app and starts it. The
first run also builds the OS, once. Open `shot.png`: a window titled "Tip Calculator" with a button.

## 3. Write the app

Replace `src/main.rs` with:

```rust
//! Tip Calculator: a bill, a tip percentage, the total.
#![no_std]
#![no_main]

use sensdk::prelude::*;

/// "12.50" -> 1250 cents. There is no floating point on SenOS: money is counted in cents.
fn parse_cents(text: &str) -> Option<u32> {
    let (whole, frac) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    let whole: u32 = whole.parse().ok()?;
    let frac: u32 = match frac.len() {
        0 => 0,
        1 => frac.parse::<u32>().ok()? * 10,
        2 => frac.parse().ok()?,
        _ => return None,
    };
    whole.checked_mul(100)?.checked_add(frac)
}

fn money(cents: u32) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// The file that remembers the tip percentage, in the app's own data folder (no permission needed).
fn percent_file() -> Option<String> {
    app::data_dir().map(|dir| fs::join(&dir, "percent.txt"))
}

fn main(_args: Vec<String>) {
    let mut bill = String::new();
    let saved = percent_file().and_then(|path| fs::read_to_string(&path).ok());
    let mut percent: u32 = saved.and_then(|text| text.trim().parse().ok()).unwrap_or(15);
    let mut first_frame = true;

    ui::run("Tip Calculator", 340, 300, |ui| {
        ui.title("Tip");
        ui.label("Bill amount");
        if first_frame {
            ui.autofocus(); // the text input below gets the keyboard
            first_frame = false;
        }
        ui.text_input(&mut bill);

        ui.row(|ui| {
            for p in [10, 15, 20] {
                let clicked = if p == percent { ui.primary_button(&format!("{}%", p)) } else { ui.button(&format!("{}%", p)) };
                if clicked {
                    percent = p;
                    if let Some(path) = percent_file() {
                        let _ = fs::save(&path, format!("{}\n", p).as_bytes());
                    }
                    println!("tip-calc: tip set to {}%", p);
                }
            }
        });

        match parse_cents(&bill) {
            Some(cents) => {
                let tip = cents * percent / 100;
                ui.bold(&format!("Tip {}   Total {}", money(tip), money(cents + tip)));
            }
            None if bill.trim().is_empty() => ui.muted("Type the amount, for example 42.50"),
            None => ui.colored("That is not an amount", ui::theme::danger()),
        }
    });
}

sensdk::app!(main);
```

What to notice:

- **The closure is the whole interface.** `ui::run` calls it once per event. Each widget call draws the widget
  and returns what the user just did: `ui.button(..)` is `true` in the one call in which it was clicked.
- **State is ordinary variables** (`bill`, `percent`) declared before `ui::run`.
- **`ui.row`** puts the three buttons side by side. The text input takes the whole width, so it is on a line of
  its own.
- **No `std`, no floats.** `String`, `Vec`, `format!` come from the prelude. Amounts are integers.
- **Colors come from `ui::theme`**, so the app follows dark mode.
- **`println!`** goes to the console: that is how a test (or an AI) knows what happened. The line starts with
  the app's name so that it cannot be confused with anything else on the console.
- User input is parsed with `Option`, never `unwrap()`.

## 4. Run it again and use it

```sh
senapp run                       # replaces the running session
senapp type "80"
senapp click 298 221             # the 20% button; take a screenshot first to find positions
senapp log --wait-for "tip-calc: tip set to 20%" --timeout 10
senapp screenshot -o shot.png    # shows: Tip 16.00   Total 96.00
```

`log --wait-for` is how to wait for the app: input is delivered asynchronously, so check that the app has
reacted before the next step or before taking the screenshot that proves it.

If the build fails, the compiler's messages are printed (on stderr) and the exit code is 1. Fix the first
error and run again. If the app ends at once, `senapp log` shows why (a panic prints
`[rust] app panicked: ...`).

## 5. Keep data

The app's own data folder needs no permission and is the place for everything it saves; the calculator keeps
its percentage there. `fs::save` replaces a file all at once and returns when the new content is on the disk; `fs::write` is for
what may be lost in a power cut a few seconds later.

`senapp run` starts from an empty disk each time; `senapp run --keep-disk` keeps the disk of the previous run,
which is how to test that data survives a restart:

```sh
senapp run --keep-disk
senapp screenshot -o shot.png    # the 20% button is still the selected one
senapp shell "cat /home/dev/.appdata/tip-calc/percent.txt"
```

The template `files` (`senapp new my-journal --template files`) is a complete example.

## 6. Permissions

The calculator needs none: `permissions =` stays empty. An app that wants more declares it in `package.conf`,
for example `permissions = documents, network`, and the user is asked in a system prompt the first time the
app uses it. An app made with the SDK is sandboxed: without the line in the manifest *and* the user's yes, the
call fails (`Err`, `None` or `false`), so handle that case. The keys are listed in [permissions.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/permissions.md).

## 7. Stop

```sh
senapp stop
```

## Where next

- [sdk-api.md](sdk-api.md): every widget and function.
- `senapp new NAME --template widgets`: list, toggle, dialog, status bar in one small app.
- Packaging and installing on a real machine are planned ([sdk-design.md](sdk-design.md)).
