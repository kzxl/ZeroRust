//! # ZeroHAL
//!
//! Industrial Hardware Abstraction Layer for ZeroRust:
//! - Digital Input/Output abstractions with software Debouncing
//! - 4x Quadrature Encoder decoding with Index Z latching
//! - Fractional DDA Step/Dir pulse train generator for stepper and servo drives

#![cfg_attr(not(feature = "std"), no_std)]
#![warn(missing_docs)]

pub mod dma;
pub mod encoder;
pub mod gpio;
pub mod io;
pub mod stepdir;

pub use dma::{DmaChannel, DmaTransfer};
pub use encoder::{Direction, QuadratureDecoder};
pub use gpio::{Alternate, Analog, Input, Output, Pin};
pub use io::{Debouncer, DigitalInput, DigitalOutput, MockPin};
pub use stepdir::StepDirGenerator;
