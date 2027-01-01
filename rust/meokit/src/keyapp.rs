//! Web passwords kept in KeyApp (include/keyapp.h; docs/keyapp-design.md, "Web passwords"): ask the system to
//! save one, or to give back one this app saved before. The user answers in a window of KeyApp over the app's
//! window; the app can never list the vault. Only a vendor-signed package may ask.
use crate::fs::{Error, Result};
use crate::ui::Ui;
use alloc::string::String;
use core::sync::atomic::{compiler_fence, Ordering};

const ORIGIN_MAX: usize = 256; // KEYAPP_ORIGIN_MAX
const SECRET_MAX: usize = 256; // KEYAPP_SECRET_MAX

const SAVE: u32 = 1;
const FILL: u32 = 2;

#[repr(C)]
struct Ask {
    size: u32,
    kind: u32,
    origin: [u8; ORIGIN_MAX],
    account: [u8; SECRET_MAX],
    secret: [u8; SECRET_MAX],
}

#[repr(C)]
struct Answer {
    size: u32,
    result: u32,
    account: [u8; SECRET_MAX],
    secret: [u8; SECRET_MAX],
}

extern "C" {
    fn keyapp_ask(win: i32, ask: *const Ask) -> i32;
    fn keyapp_cancel(win: i32, request: i32) -> i32;
    fn keyapp_take(win: i32, out: *mut Answer) -> i32;
}

/// A password handed to the app. Its memory is zeroed when it is dropped.
pub struct Password(String);

impl Password {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Drop for Password {
    fn drop(&mut self) {
        // SAFETY: zeros are valid UTF-8
        wipe(unsafe { self.0.as_mut_vec() });
    }
}

fn wipe(bytes: &mut [u8]) {
    for b in bytes {
        // SAFETY: a valid, aligned byte; volatile so that the write is not left out
        unsafe { core::ptr::write_volatile(b, 0) };
    }
    compiler_fence(Ordering::SeqCst);
}

/// How a request ended.
pub enum Outcome {
    /// Saved under this account (the user may have corrected it).
    Saved(String),
    Filled { account: String, password: Password },
    NotNow,
    /// The user does not want to be asked about this site: the app remembers that.
    Never,
    /// Nothing is saved for this origin and account.
    NotSaved,
    /// The vault cannot be read or written.
    Failed,
    Cancelled,
}

/// A question that is waiting for the user. Dropping it does not take it back; `cancel` does.
pub struct Request {
    window: i32,
    id: i32,
}

fn put(field: &mut [u8], text: &str) -> Result<()> {
    if text.len() >= field.len() || text.bytes().any(|b| b == 0) {
        return Err(Error(22));
    }
    field[..text.len()].copy_from_slice(text.as_bytes());
    Ok(())
}

fn text(field: &[u8]) -> String {
    let n = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..n]).into_owned()
}

fn ask(ui: &mut Ui, kind: u32, origin: &str, account: &str, password: &str) -> Result<Request> {
    let mut a = Ask { size: core::mem::size_of::<Ask>() as u32, kind, origin: [0; ORIGIN_MAX], account: [0; SECRET_MAX], secret: [0; SECRET_MAX] };
    put(&mut a.origin, origin)?;
    put(&mut a.account, account)?;
    put(&mut a.secret, password)?;
    let window = ui.window_id();
    // SAFETY: `a` is a complete c3_keyapp_ask
    let r = unsafe { keyapp_ask(window, &a) };
    wipe(&mut a.secret);
    if r < 0 {
        return Err(Error(-r));
    }
    Ok(Request { window, id: r })
}

/// Ask the user to keep `password` for `account` at `origin` ("https://host[:port]"). The window has the focus
/// and had a click or key press in the last half minute: call it once the site has accepted the sign-in.
pub fn ask_save(ui: &mut Ui, origin: &str, account: &str, password: &str) -> Result<Request> {
    ask(ui, SAVE, origin, account, password)
}

/// Ask for a password this app saved for `origin`; with an empty `account` the user picks among them. It needs a
/// click or key press that has just happened.
pub fn ask_fill(ui: &mut Ui, origin: &str, account: &str) -> Result<Request> {
    ask(ui, FILL, origin, account, "")
}

impl Request {
    /// The outcome, once; `None` while the user has not answered. Call it on every run of the window.
    pub fn poll(&self, ui: &mut Ui) -> Option<Outcome> {
        let result = ui.keyapp_answered(self.id as u32)?;
        let mut out = Answer { size: core::mem::size_of::<Answer>() as u32, result: 0, account: [0; SECRET_MAX], secret: [0; SECRET_MAX] };
        // Only a saved or filled request keeps an answer to fetch
        let taken = (result == 1 || result == 2) && unsafe { keyapp_take(self.window, &mut out) } == 0;
        let outcome = match result {
            1 if taken => Outcome::Saved(text(&out.account)),
            2 if taken => Outcome::Filled { account: text(&out.account), password: Password(text(&out.secret)) },
            3 => Outcome::NotNow,
            4 => Outcome::Never,
            5 => Outcome::NotSaved,
            6 => Outcome::Failed,
            _ => Outcome::Cancelled,
        };
        wipe(&mut out.secret);
        Some(outcome)
    }

    /// Take the question back, for example when the page it was about is left. No outcome follows.
    pub fn cancel(self) {
        unsafe { keyapp_cancel(self.window, self.id) };
    }
}
