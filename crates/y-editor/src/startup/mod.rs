//! Starting the program: the command line, the running instance a second
//! start hands over to, the place a file is asked at, and what the editor and
//! its settings app say to each other. Only gathers; the code is in the files.

pub(crate) mod instance;
pub mod ipc;
pub(crate) mod location;
pub(crate) mod run;
