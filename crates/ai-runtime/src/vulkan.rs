//! Which Vulkan adapter is the router's device (feature `vulkan`).
//!
//! Vulkan lists the adapters in its own order, which is not the order of sysfs or `nvidia-smi`
//! (on the reference machine the display card, the A1000, comes first). A GPU runtime that took
//! "the default adapter" would run on the wrong card, so the router's choice is matched by PCI
//! vendor and device id instead. The result names the adapter by kind and by its position among
//! the adapters of that kind, which is what Burn's `DeviceKind::DiscreteGpu(n)` and
//! `IntegratedGpu(n)` take.

use cfa4_route::{Device, Vendor};

/// What kind of adapter a [`VulkanAdapter`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdapterClass {
    Discrete,
    Integrated,
}

/// An adapter: its kind and its index among the adapters of that kind, in Vulkan's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VulkanAdapter {
    pub class: AdapterClass,
    pub index: usize,
}

/// The adapter that is the router's `device`, or the English reason there is none.
pub fn adapter_for(device: &Device) -> Result<VulkanAdapter, String> {
    let want_vendor = match device.vendor {
        Vendor::Nvidia => 0x10de,
        Vendor::Amd => 0x1002,
        Vendor::Intel => 0x8086,
        _ => return Err("the device's maker is not known to Vulkan".into()),
    };
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let infos: Vec<(u32, u32, wgpu::DeviceType)> = adapters.iter().map(|a| a.get_info()).map(|i| (i.vendor, i.device, i.device_type)).collect();
    pick(&infos, want_vendor, device.pci_device)
}

/// `infos`: (PCI vendor id, PCI device id, adapter type) in Vulkan's order.
pub fn pick(infos: &[(u32, u32, wgpu::DeviceType)], vendor: u32, pci_device: Option<u16>) -> Result<VulkanAdapter, String> {
    let (mut discrete, mut integrated) = (0usize, 0usize);
    for &(v, dev, kind) in infos {
        let (class, index) = match kind {
            wgpu::DeviceType::DiscreteGpu => {
                discrete += 1;
                (AdapterClass::Discrete, discrete - 1)
            }
            wgpu::DeviceType::IntegratedGpu => {
                integrated += 1;
                (AdapterClass::Integrated, integrated - 1)
            }
            _ => continue,
        };
        if v == vendor && pci_device.is_none_or(|p| u32::from(p) == dev) {
            return Ok(VulkanAdapter { class, index });
        }
    }
    Err("no Vulkan adapter matches this device".into())
}

#[cfg(test)]
mod tests {
    use cfa4_route::{DeviceId, DeviceKind};

    use super::*;

    /// The reference machine: Vulkan lists the A1000 (display) first and the A4000 second.
    #[test]
    fn the_router_choice_maps_to_the_matching_adapter_not_the_first() {
        let adapters =
            [(0x10de, 0x25b0, wgpu::DeviceType::DiscreteGpu), (0x10de, 0x24b0, wgpu::DeviceType::DiscreteGpu), (0x10005, 0x0, wgpu::DeviceType::Cpu)];
        assert_eq!(pick(&adapters, 0x10de, Some(0x24b0)), Ok(VulkanAdapter { class: AdapterClass::Discrete, index: 1 }));
        assert_eq!(pick(&adapters, 0x10de, Some(0x25b0)), Ok(VulkanAdapter { class: AdapterClass::Discrete, index: 0 }));
        assert!(pick(&adapters, 0x1002, None).is_err());
        assert!(pick(&adapters, 0x10de, Some(0x1234)).is_err());
    }

    #[test]
    fn integrated_adapters_are_counted_apart() {
        let adapters = [(0x8086, 0x46a6, wgpu::DeviceType::IntegratedGpu), (0x10de, 0x24b0, wgpu::DeviceType::DiscreteGpu)];
        assert_eq!(pick(&adapters, 0x8086, None), Ok(VulkanAdapter { class: AdapterClass::Integrated, index: 0 }));
        assert_eq!(pick(&adapters, 0x10de, None), Ok(VulkanAdapter { class: AdapterClass::Discrete, index: 0 }));
    }

    #[test]
    fn an_unknown_maker_has_no_adapter() {
        let d = Device {
            id: DeviceId::new("gpu:0").unwrap(),
            kind: DeviceKind::Gpu,
            vendor: Vendor::Other,
            name: "x".into(),
            driver: None,
            pci_device: None,
            free_memory_mb: None,
        };
        assert!(adapter_for(&d).is_err());
    }
}
