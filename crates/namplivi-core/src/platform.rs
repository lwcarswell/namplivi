//! The system the application runs on, given as an argument to every decision that depends on
//! it, so that the core decides for Windows and for the Mac on any machine.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Platform {
    Windows,
    Mac,
}
