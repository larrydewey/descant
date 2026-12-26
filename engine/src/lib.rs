//! The music engine behind Descant. No UI, no I/O beyond explicit file calls.
//!
//! Music is stored by position, not by bar. Bars, ties, rests and beams are worked out when
//! the score is notated, so changing the meter re-bars everything correctly.
pub mod bars;
pub mod edit;
pub mod engrave;
pub mod entry;
pub mod file;
pub mod harmony;
pub mod import;
pub mod instruments;
pub mod midi;
pub mod midi_in;
pub mod model;
pub mod mscx;
pub mod musicxml;
pub mod notate;
pub mod proof;
pub mod signs;
