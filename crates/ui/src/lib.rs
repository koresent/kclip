pub mod app;
pub mod assets;
pub mod card;
pub mod launcher;
pub mod player;
pub mod theme;
pub mod top_bar;

pub use app::{run_resident_ui, UiEvent};

#[cfg(test)]
mod tests;
