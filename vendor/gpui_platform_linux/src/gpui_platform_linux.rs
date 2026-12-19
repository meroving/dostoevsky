#![cfg(any(target_os = "linux", target_os = "freebsd"))]
mod linux;

pub use linux::{current_platform, linux_platform};
// dostoevsky patch (dsky-67pw.3): see `hand_activation_token`.
pub use linux::hand_activation_token;
