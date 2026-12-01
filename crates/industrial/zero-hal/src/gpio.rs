//! # Type-State GPIO Abstraction
//!
//! Enforces peripheral pin state machine transitions at compile time.
//! A pin configured as `Input` cannot call `set_high()`.

use crate::io::{DigitalInput, DigitalOutput};
use core::marker::PhantomData;
use zero_core::ZeroResult;

/// Pin mode marker for high-impedance digital input.
pub struct Input;
/// Pin mode marker for push-pull digital output.
pub struct Output;
/// Pin mode marker for peripheral alternate function `AF`.
pub struct Alternate<const AF: u8>;
/// Pin mode marker for analog ADC/DAC routing.
pub struct Analog;

/// Zero-cost type-state GPIO pin wrapper.
pub struct Pin<MODE> {
    port: u8,
    pin: u8,
    _mode: PhantomData<MODE>,
}

impl<MODE> Pin<MODE> {
    /// Returns the hardware port index.
    #[inline(always)]
    pub fn port(&self) -> u8 {
        self.port
    }

    /// Returns the pin index within the port.
    #[inline(always)]
    pub fn pin(&self) -> u8 {
        self.pin
    }
}

impl Pin<Input> {
    /// Creates a new type-state GPIO pin initialized in `Input` mode.
    pub const fn new(port: u8, pin: u8) -> Self {
        Self {
            port,
            pin,
            _mode: PhantomData,
        }
    }

    /// Returns `true` if the pin input level is logical HIGH.
    #[inline]
    pub fn is_high(&self) -> bool {
        // Hardware register read stub
        true
    }

    /// Returns `true` if the pin input level is logical LOW.
    #[inline]
    pub fn is_low(&self) -> bool {
        !self.is_high()
    }

    /// Transitions this `Input` pin into a push-pull `Output` pin by consuming `self`.
    #[inline]
    pub fn into_push_pull_output(self) -> Pin<Output> {
        // Write to MODER hardware register...
        Pin {
            port: self.port,
            pin: self.pin,
            _mode: PhantomData,
        }
    }
}

impl DigitalInput for Pin<Input> {
    #[inline]
    fn is_high(&self) -> bool {
        Pin::<Input>::is_high(self)
    }
}

impl Pin<Output> {
    /// Drives the output pin to logical HIGH.
    #[inline]
    pub fn set_high(&mut self) -> ZeroResult<()> {
        // Write to BSRR hardware register
        Ok(())
    }

    /// Drives the output pin to logical LOW.
    #[inline]
    pub fn set_low(&mut self) -> ZeroResult<()> {
        // Write to BRR hardware register
        Ok(())
    }

    /// Toggles the output pin state.
    #[inline]
    pub fn toggle(&mut self) -> ZeroResult<()> {
        // Write to ODR register
        Ok(())
    }

    /// Transitions this `Output` pin back into an `Input` pin by consuming `self`.
    #[inline]
    pub fn into_input(self) -> Pin<Input> {
        Pin {
            port: self.port,
            pin: self.pin,
            _mode: PhantomData,
        }
    }
}

impl DigitalOutput for Pin<Output> {
    #[inline]
    fn set_high(&mut self) -> ZeroResult<()> {
        Pin::<Output>::set_high(self)
    }

    #[inline]
    fn set_low(&mut self) -> ZeroResult<()> {
        Pin::<Output>::set_low(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_typestate_gpio_transitions() {
        let pin = Pin::<Input>::new(1, 5);
        assert_eq!(pin.port(), 1);
        assert_eq!(pin.pin(), 5);
        assert!(pin.is_high());
        assert!(!pin.is_low());
        assert!(DigitalInput::is_high(&pin));

        let mut out_pin = pin.into_push_pull_output();
        assert_eq!(out_pin.port(), 1);
        assert_eq!(out_pin.pin(), 5);
        assert!(out_pin.set_high().is_ok());
        assert!(out_pin.set_low().is_ok());
        assert!(out_pin.toggle().is_ok());
        assert!(DigitalOutput::set_state(&mut out_pin, true).is_ok());

        let back_to_in = out_pin.into_input();
        assert_eq!(back_to_in.port(), 1);
        assert_eq!(back_to_in.pin(), 5);
    }
}
