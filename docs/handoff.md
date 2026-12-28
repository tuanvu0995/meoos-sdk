# Handing data to another app

One app gives another a piece of data or a file, by type: a mail program passes an invitation to the calendar, a
viewer passes a contact card to Contacts. The receiver gets bytes or a read-only descriptor, never a path or an
argument. This page also describes the `contacts` permission.

## What MeoOS you need

| | |
|---|---|
| Released MeoOS | **0.1.3** (interface 13) or newer |
| MeoOS built from source | interface 11 or newer. Some trees that say 10 have the system calls, others do not; none that says 9 or lower has them |

`C3_ABI_VERSION` in this SDK is still 5: the hand-off and `contacts` declarations are newer than the rest of its
headers, so the number here says nothing about them ([versioning.md](versioning.md#changing-the-interface)).

What a package that uses them does on an older MeoOS, such as 0.1.2 (interface 9):

| Your package has | On the older system |
|---|---|
| `permissions = contacts` | **It does not install**: "its list of permissions is damaged". The system refuses a permission it does not know, and the whole list with it. An app that must also install there cannot declare `contacts` |
| `accepts = ...` | It installs and runs. The list is ignored, and nothing is ever handed to the app |
| a call of `handoff::send` or `handoff::take` | `Err(handoff::Error::Other(38))` (`ENOSYS`). Treat it as "this system cannot hand over" |
| `ui.handoff_requested()` | Always false: window event 24 is never sent |

## In an app

The calls are in the toolkit crate `meokit`, which `meosdk` is built on and does not re-export for hand-off. Add it
beside `meosdk` in `Cargo.toml`:

```toml
meokit = { path = ".sdk/rust/meokit" }
```

In C: `include/handoff.h` (`handoff_send`, `handoff_take`).

## Sending

```rust
use meokit::handoff::{self, Payload, Verb};

// in the handling of a click or key press
handoff::send(Verb::Add, "text/calendar", None, Payload::Data(&bytes))?;
handoff::send(Verb::Open, "application/pdf", Some("pdf"), Payload::File(&file))?;
```

| Argument | Meaning |
|---|---|
| verb | `Verb::Open` (show it) or `Verb::Add` (offer to add it to your own data) |
| type | MIME type, lower case, no parameters, no wildcard, at most 63 bytes |
| target | app id, or `None`: the system finds the app |
| payload | `Data`: 1 byte to 1 MiB, copied by the call. `File`: a regular file open for reading only |

Rules:

* Only while a window of the sender has the focus, within one second of a real click or key press in it, once for
  each. Never in the background, with a locked screen, while a question is up, or from a restricted or masked
  process. No permission is needed.
* The user sees who receives: when the sender is sandboxed (an app made with this SDK is), or when more than one
  app takes the type, a sheet of the system names the sender and the receiver and lets the user choose. The
  receiver is then raised, and started first if it is not running.
* One item waits per receiving app, four apps at most. It is dropped after 60 seconds if not taken, and at a
  lock, a log out or a sign-in. The sheet offers five apps at most.
* `Ok` means the system has taken the item over. The sender is not told whether the user cancelled.

| Error | Meaning |
|---|---|
| `Refused` | not allowed now |
| `Invalid` | a bad type, id or descriptor |
| `TooLarge` | more than 1 MiB of data |
| `Nothing` | no app, or not the named one, takes this verb and type |
| `Busy` | an item already waits for that app, or a question is up |
| `Other(n)` | another error number of the system; 38 on a MeoOS without hand-off |

## Receiving

Declare what the app takes in `package.conf`, verb and type, entries separated by commas, at most 32. A type may
end in `/*` here.

```
accepts = add text/calendar, open text/calendar
```

The list is part of the signed package (the file `app.handoff`), so **only an installed package receives**. A
development build started with `meoapp run` is never offered anything.

The item is for the app, not for a window. Fetch it at start and again after each sign that something waits, each
time until `Nothing`: several events may come before the app looks. A `ui` app asks `ui.handoff_requested()` in its
frame, true once after any number of events (window event 24, `WIN_EV_HANDOFF`).

```rust
loop {
    match handoff::take() {
        Ok(item) => { /* item.verb, item.mime, item.source (app id), item.content: Data or File */ }
        Err(handoff::Error::Nothing) => break,
        Err(_) => break, // a real fault
    }
}
```

An app that runs more than once gets the item in the instance used last. Treat the content as untrusted input, and
ask the user before an `add` changes anything.

In `meoapp preview` there are no other apps: `send` says `Nothing`, and nothing arrives.

## Contacts permission

| | |
|---|---|
| Name in `package.conf` | `permissions = contacts` (`Permission::Contacts`) |
| Folder | `<home>/.appdata/contacts/`, one vCard file per person ([contacts.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/contacts.md)) |
| Access | read only, the signed-in user's own |
| Decision | the user is asked at first use; Settings > Privacy changes it |

It opens exactly that folder: not the listing of `.appdata`, and no other folder whose name begins the same way.
"All files" does not include it. On a MeoOS older than the versions above, see
[What MeoOS you need](#what-meoos-you-need).

## Numbers

System calls `0x1110` (send) and `0x1111` (take), block `0x1110`-`0x111F`; window event 24; permission bit 21.
