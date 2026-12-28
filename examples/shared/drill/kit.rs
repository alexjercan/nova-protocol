//! The verbs the drills abuse the game with. Each one goes through the path
//! the game itself uses: the scenario's spawn action, the command shell's
//! dispatcher, the input table's own bindings, a button's own activation.
//!
//! Every name is reachable as `kit::name`; the files only group them.

mod bodies;
mod carving;
mod chance;
mod claims;
mod pilot;
mod scene;
mod screens;
mod trade;
mod yard;

pub use self::{
    bodies::*, carving::*, chance::*, claims::*, pilot::*, scene::*, screens::*, trade::*, yard::*,
};
