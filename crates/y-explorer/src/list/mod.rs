//! The file list: reading a folder (`read`), the list shown, sorted and
//! filtered (`controller`), its window (`control`), and what is marked on its
//! rows: cut or copied files, the name box of a rename. Only gathers; the code
//! is in the files.

pub mod clipfiles;
pub mod clipmarks;
pub mod control;
pub mod controller;
pub mod fileops;
pub mod marks;
pub mod name_box;
pub mod read;
pub mod watch;
