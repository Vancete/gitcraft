//! gitcraft: a small, personal visual git client (egui front end over the git command line).

pub mod app;
pub mod askpass;
mod avatars;
mod code_theme;
mod desktop_entry;
mod forge;
mod form;
mod gh_account;
mod git;
mod graph;
mod icons;
mod manual;
mod repo;
mod settings;
mod shell_path;
mod tab_look;
mod terminal;
mod theme;
mod update;
mod vscode;
pub mod window_controls;

pub use icons::ButtonKind;
