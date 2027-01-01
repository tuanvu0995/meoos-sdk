//! Syntax colors for a text that is edited: a language described by data (`lang`), the coloring of one line
//! (`scan`) and the states that carry comments and strings from line to line (`cache`). No language is built in
//! and nothing here draws, so it is tested on the host (`tools/test_highlight.rs`).

#[path = "highlight/cache.rs"]
pub mod cache;
#[path = "highlight/lang.rs"]
pub mod lang;
#[path = "highlight/scan.rs"]
pub mod scan;

pub use cache::{matching_bracket, Cache};
pub use lang::Language;
pub use scan::{scan_line, Kind, State, LINE_MAX};
