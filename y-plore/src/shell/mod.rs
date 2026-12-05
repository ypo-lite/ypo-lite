//! What acts on files and the shell: file operations, the clipboard's file
//! lists, the folder watchers and the shell's own menu (in a helper process,
//! `menuhost`, behind our popup menu, `controls::popmenu`).

pub mod clipfiles;
pub mod dragdrop;
pub mod fileops;
pub mod menuhost;
pub mod shellmenu;
pub mod treewatch;
pub mod watch;
