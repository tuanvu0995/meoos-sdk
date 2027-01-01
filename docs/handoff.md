# Handing data to another app

One app gives another a piece of data or a file, by type: a mail program passes an invitation to the calendar, a
viewer passes a contact card to Contacts. The receiver gets bytes or a read-only descriptor, never a path or an
argument. This page also describes the Contacts permission.

```mermaid
sequenceDiagram
    participant S as sender
    participant K as proc/sys_handoff.c
    participant D as display server (gui/handoff.c)
    participant T as receiver
    S->>K: handoff_send (verb, type, data or descriptor)
    K->>D: click or key press still unused?
    K->>K: which apps declare the pair
    K->>D: item and candidates
    D->>D: sheet, if the sender is sandboxed or there is a choice
    D->>T: raise or start; window event 24
    T->>K: handoff_take
    K->>T: bytes, or a new read-only descriptor
```

## Sending

```c
/* include/handoff.h */
int handoff_send(const struct c3_handoff *h);      /* 0 or -errno */
```

```rust
// meokit::handoff
send(Verb::Add, "text/calendar", None, Payload::Data(&bytes))?;
send(Verb::Open, "application/pdf", Some("pdf"), Payload::File(&file))?;
```

| Field | Meaning |
|---|---|
| `verb` | `C3_HANDOFF_OPEN` (show it) or `C3_HANDOFF_ADD` (offer to add it to your own data) |
| `type` | MIME type, lower case, no parameters, no wildcard, at most 63 bytes |
| `target` | app id, or none: the system finds the app |
| `data`, `bytes` | 1 byte to 1 MiB, copied by the call; or |
| `fd` | a descriptor of a regular file, open for reading only, that the sender holds |

Rules:

* Only while a window of the sender has the focus, within one second of a real click or key press in it, once for
  each. Never in the background, with a locked screen, while a question is up, or from a restricted or masked
  process. No permission is needed.
* The user sees who receives: when the sender is sandboxed, or when more than one app takes the type, a sheet of
  the system names the sender and the receiver (and lets the user choose). The receiver is then raised, and started
  first if it is not running.
* One item waits per receiving app, four apps at most. It is dropped after 60 seconds if not taken, and at a
  lock, a log out or a sign-in (the sheet closes with it).
* The sheet belongs to the display server: injected input is dropped while it is up, and its confirming key and
  button count only after 0.4 s. It offers five apps at most.
* 0 means the system has taken the item over. The sender is not told whether the user cancelled.

| Error | Meaning |
|---|---|
| `-EPERM` | not allowed now |
| `-EINVAL` | bad description |
| `-EBADF`, `-EACCES` | not a descriptor that may be passed on |
| `-E2BIG` | more than 1 MiB of data |
| `-ENOENT` | no app, or not the named one, takes this verb and type |
| `-EBUSY` | an item already waits for that app, or a question is up |
| `-ENOMEM`, `-EMFILE` | no memory; too many references to the file |

## Receiving

Declare what the app takes in its `package.conf`, verb and type, entries separated by commas. A type may end in
`/*` here. The list is part of the signed package: `tools/c3pkg.py` stores it as `app.handoff` (system apps: it goes into
the system image with `package.conf`, `tools/genapps.py`). At most 32 entries. An app made with the SDK declares
it the same way.

    accepts = add text/calendar, open text/calendar

The item is for the app, not for a window. Call `handoff_take` at start, before or after the first window is made,
and again on each **window event 24** (`WIN_EV_HANDOFF`, `meokit::win::EV_HANDOFF`), which a running instance gets.
Each time, call it until it says `Nothing`: the events are only a sign that something waits, and several may come
before the app looks. An app that runs more than once gets it in the instance used last. An app built with
`meokit::ui` asks `ui.handoff_requested()` in its frame: it is true once after any number of events, and the app then
fetches until nothing is left. Calendar takes one item at a time and the next one when the first is dealt with. Contacts fetches until nothing is
left and keeps up to 8 items in order; when 8 wait it stops and fetches again as soon as one is shown. What it has
not fetched stays with the system, which holds one item per app (a sender is told `-EBUSY` until it is fetched) and
drops it after 60 s.

```c
int handoff_take(struct c3_handoff_item *out, void *data, uint32_t max);   /* out->size set by the caller */
```

```rust
loop {
    match meokit::handoff::take() {
        Ok(item) => { /* item.verb, item.mime, item.source (app id), item.content: Data or File */ }
        Err(meokit::handoff::Error::Nothing) => break,
        Err(e) => { /* a real fault */ break }
    }
}
```

`-ENOENT` (`Nothing`) means nothing waits. `-ERANGE` means `data` is too small: `out->bytes` says how much is
needed and the item keeps waiting. A receiver treats the content as untrusted input, and asks the user before an
`add` changes anything.

## Contacts permission

| | |
|---|---|
| Name in `package.conf` | `permissions = contacts` (`meokit::sandbox::Permission::Contacts`, `SBX_CONTACTS`, bit 21) |
| Folder | `<home>/.appdata/contacts/`, one vCard file per person ([contacts.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/contacts.md)) |
| Access | read only, the signed-in user's own |
| Decision | the user is asked at first use; Settings > Privacy changes it |

It opens exactly that folder: not the listing of `.appdata`, and no other folder whose name begins the same way.
"All files" does not include it.

## Numbers

System calls `0x1110` (send) and `0x1111` (take), block `0x1110`-`0x111F`; window event 24; permission bit 21;
interface version (`C3_ABI_VERSION`) 9.
