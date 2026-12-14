//! Navigation primitives; activity ownership lives in ui::activity.
// R1 introduces the reusable API before R2-R4 register production targets.
#[allow(dead_code)]
pub mod controller;
#[allow(dead_code)]
pub mod keymap;
pub mod sdl;
pub mod menu;
pub mod preferences;
#[allow(dead_code)]
pub mod widgets;

pub mod surface;
