//! Who a command may answer about.

use bevy::prelude::*;

/// Present when commands answer only about what the player owns: every
/// process-channel session. Absent in the graphical game and the editor,
/// where a command may name any live hull.
///
/// The executor reads it. Under it a ship or station argument resolves only
/// a hull the player controls, flies with, or owns; a miss lists only those;
/// and a command whose whole answer is scenario internals is refused. A
/// channel agent then reads what a player could see, and no more. Inserted
/// once at launch and never removed, so a fresh run does not lift it.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PlayerScopedCommands;
