//! What acts on files and the shell: file operations, the clipboard's file
//! lists, the folder watchers and the shell's own menu (in a helper process,
//! `menuhost`, behind our popup menu, `controls::popmenu`).

pub use y_explorer::list::clipfiles;
pub mod direct;
pub mod dragdrop;
pub use y_explorer::list::fileops;
pub mod menuhost;
pub mod openhost;
mod pathlist;
pub mod properties;
pub mod shellmenu;
pub use y_explorer::list::watch;
pub use y_git::watch as treewatch;
