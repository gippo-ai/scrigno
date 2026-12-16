//! Recovering an account whose Secret Key was lost, from shares kept by people or in places you trust.
//!
//! The Secret Key is split with Shamir's scheme into `count` shares, any `threshold` of which bring it back.
//! Shares alone open nothing: the vault still needs the master password. They are worth what a lost Emergency Kit
//! is worth, no more, so a stolen share (or K of them) does not weaken the vault below that.

mod gf256;
pub mod shamir;
pub mod share;
