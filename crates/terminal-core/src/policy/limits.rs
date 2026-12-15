//! Hard resource and protocol bounds (images, OSC payloads, paste chunks).

/// Hard limits guarding image decoding against decompression bombs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageLimits {
    /// Maximum encoded payload size in bytes (e.g. sixel/kitty/iTerm2).
    pub max_payload_bytes: usize,
    /// Maximum decoded image width in pixels.
    pub max_width: u32,
    /// Maximum decoded image height in pixels.
    pub max_height: u32,
    /// Maximum total decoded pixel count (`width * height`).
    pub max_pixels: u64,
}

impl Default for ImageLimits {
    fn default() -> Self {
        Self {
            max_payload_bytes: 16 * 1024 * 1024, // 16 MiB
            max_width: 4096,
            max_height: 4096,
            max_pixels: 16_777_216, // 4096 * 4096 (~64 MiB RGBA)
        }
    }
}

/// Error returned when an image payload violates configured safety bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LimitViolation {
    #[error("payload exceeds maximum size of {max} bytes (got {actual})")]
    PayloadTooLarge { actual: usize, max: usize },
    #[error("image dimensions {width}x{height} exceed allowed bounds")]
    DimensionsExceeded { width: u32, height: u32 },
    #[error("decoded pixel count {actual} exceeds limit {max}")]
    TooManyPixels { actual: u64, max: u64 },
}

impl ImageLimits {
    /// Validates raw payload size before any decoding occurs.
    pub fn validate_payload_size(self, len: usize) -> Result<(), LimitViolation> {
        if len > self.max_payload_bytes {
            return Err(LimitViolation::PayloadTooLarge {
                actual: len,
                max: self.max_payload_bytes,
            });
        }
        Ok(())
    }

    /// Validates image dimensions before allocating a pixel buffer.
    pub fn validate_dimensions(self, width: u32, height: u32) -> Result<(), LimitViolation> {
        if width == 0 || height == 0 || width > self.max_width || height > self.max_height {
            return Err(LimitViolation::DimensionsExceeded { width, height });
        }
        let pixels = u64::from(width).saturating_mul(u64::from(height));
        if pixels > self.max_pixels {
            return Err(LimitViolation::TooManyPixels {
                actual: pixels,
                max: self.max_pixels,
            });
        }
        Ok(())
    }
}

/// Maximum OSC payload retained by the streaming OSC tap (bytes).
pub const MAX_OSC_PAYLOAD_BYTES: usize = 64 * 1024;

/// Maximum bytes written to the PTY in a single chunk during large pastes.
pub const PTY_PASTE_CHUNK_BYTES: usize = 4096;
