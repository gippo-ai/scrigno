//! Filling logins in the browser, when the person asks for it there.
//!
//! The extension (`extension/`) reads a page only after the person calls it on that page. It hands the page's origin to
//! `scrigno`, which the browser starts as its local program (`host`) and which passes the question on to the running,
//! unlocked app over a local endpoint. The app alone decides which logins an address may have (`address`), asks the
//! person (`broker`), and answers with the values. Passkeys take the same way (`ceremony`, `passkeys`), and there it
//! answers with a signature: the key stays in the app. The other way round, a login typed in a page is saved when the
//! person asks for it there and confirms in the window (`saving`). A card or a person's details, which belong to no address, are
//! given only once the person has said so for that very page (`details`). See docs/THREAT_MODEL.md for what that protects and
//! what it does not.

pub mod address;
pub mod broker;
pub mod bundle;
pub mod ceremony;
pub mod connect;
pub mod details;
pub mod host;
pub mod passkeys;
pub mod protocol;
pub mod saving;

/// The extension's identifier, which the browser derives from the public key in its manifest. The other half of that key
/// was never kept. A web store may give the extension another one: it would be added here.
pub const EXTENSIONS: [&str; 1] = ["bniabpbioogmlgnmjonagkciohcbigeg"];

/// The name the extension calls the local program by.
pub const HOST: &str = "io.github.gippo_ai.scrigno";

/// Where the running app listens for the browser's local program.
pub fn endpoint() -> std::path::PathBuf {
    crate::ipc::endpoint(&crate::vault::data_dir(), "browser")
}
