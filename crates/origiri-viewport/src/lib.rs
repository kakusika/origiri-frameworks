//! `origiri-viewport`: Viewport integration bridge for Slint applications.
//!
//! Hands offscreen GPU rendering to Slint UI as an `Image` ([`ViewportBridge`],
//! one [`ViewportFrame`] per rendered frame), along with optional low-level
//! Vulkan / Ash interop utilities.

pub mod bridge;
pub mod vulkan;

pub use bridge::{ViewportBridge, ViewportFrame, recommended_wgpu_settings};
pub use vulkan::{
    OffscreenPass, VulkanContext, VulkanDeviceContext, buffer::find_memory_type_index,
};
