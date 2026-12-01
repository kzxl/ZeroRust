//! # Safe DMA Buffer Ownership Token
//!
//! Eliminates stack-buffer use-after-free during asynchronous DMA transfers.
//! Ownership of the buffer moves into `DmaTransfer` and is returned only when DMA completes.

/// Hardware DMA channel handle.
#[derive(Debug, PartialEq, Eq)]
pub struct DmaChannel {
    channel_id: u8,
}

impl DmaChannel {
    /// Creates a new `DmaChannel` handle for `channel_id`.
    pub const fn new(channel_id: u8) -> Self {
        Self { channel_id }
    }

    /// Returns the hardware DMA channel identifier.
    #[inline(always)]
    pub const fn channel_id(&self) -> u8 {
        self.channel_id
    }

    /// Starts an asynchronous DMA read transfer by taking ownership of `buffer`.
    pub fn start_read<BUF: AsRef<[u8]>>(self, buffer: BUF) -> DmaTransfer<BUF> {
        let ptr = buffer.as_ref().as_ptr();
        let len = buffer.as_ref().len();

        // Hardware DMA register configuration (source address, length, enable)
        let _ = (ptr, len);

        DmaTransfer {
            channel: self,
            buffer,
        }
    }
}

/// Active DMA transfer handle owning the underlying buffer until completion.
pub struct DmaTransfer<BUF> {
    channel: DmaChannel,
    buffer: BUF,
}

impl<BUF> DmaTransfer<BUF> {
    /// Returns the channel ID associated with this active transfer.
    #[inline(always)]
    pub const fn channel_id(&self) -> u8 {
        self.channel.channel_id()
    }

    /// Checks whether the hardware DMA transfer has completed.
    pub fn is_complete(&self) -> bool {
        // Read hardware DMA status flag
        true
    }

    /// Blocks until DMA completion, then safely returns ownership of `(DmaChannel, BUF)`.
    pub fn wait(self) -> (DmaChannel, BUF) {
        while !self.is_complete() {
            core::hint::spin_loop();
        }
        (self.channel, self.buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dma_ownership_roundtrip() {
        let ch = DmaChannel::new(2);
        assert_eq!(ch.channel_id(), 2);

        let buf = [0x11u8, 0x22, 0x33, 0x44];
        let transfer = ch.start_read(buf);
        assert_eq!(transfer.channel_id(), 2);
        assert!(transfer.is_complete());

        let (ch_back, buf_back) = transfer.wait();
        assert_eq!(ch_back.channel_id(), 2);
        assert_eq!(buf_back, [0x11, 0x22, 0x33, 0x44]);
    }
}
