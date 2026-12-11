use crate::model::{CpuArch, TargetOs};
use serde::{Deserialize, Serialize};

/// Domínio de hardware/subsistema gerenciado pela arquitetura OmniDrivers.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DriverDomain {
    Graphics,
    Audio,
    Input,
    Storage,
    Network,
}

impl DriverDomain {
    pub fn label(self) -> &'static str {
        match self {
            Self::Graphics => "Gráficos / GPU",
            Self::Audio => "Áudio",
            Self::Input => "Entrada (Teclado/Mouse/Controle)",
            Self::Storage => "Armazenamento",
            Self::Network => "Rede",
        }
    }
}

/// API ou barramento de origem requisitado por um aplicativo/SO convidado.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceDriverApi {
    Direct3D11,
    Direct3D12,
    OpenGl,
    Vulkan,
    WebGpu,
    Metal,
    Virtio,
    Wasapi,
    AlsaPulse,
    XInput,
}

impl SourceDriverApi {
    pub fn all() -> &'static [Self] {
        &[
            Self::Direct3D11,
            Self::Direct3D12,
            Self::OpenGl,
            Self::Vulkan,
            Self::WebGpu,
            Self::Metal,
            Self::Virtio,
            Self::Wasapi,
            Self::AlsaPulse,
            Self::XInput,
        ]
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "d3d11" | "dx11" | "direct3d11" => Some(Self::Direct3D11),
            "d3d12" | "dx12" | "direct3d12" => Some(Self::Direct3D12),
            "opengl" | "gl" => Some(Self::OpenGl),
            "vulkan" | "vk" => Some(Self::Vulkan),
            "webgpu" | "wgpu" => Some(Self::WebGpu),
            "metal" => Some(Self::Metal),
            "virtio" => Some(Self::Virtio),
            "wasapi" => Some(Self::Wasapi),
            "alsa" | "pulse" | "pipewire" => Some(Self::AlsaPulse),
            "xinput" | "gamepad" | "input" => Some(Self::XInput),
            _ => None,
        }
    }

    pub fn domain(self) -> DriverDomain {
        match self {
            Self::Direct3D11
            | Self::Direct3D12
            | Self::OpenGl
            | Self::Vulkan
            | Self::WebGpu
            | Self::Metal => DriverDomain::Graphics,
            Self::Wasapi | Self::AlsaPulse => DriverDomain::Audio,
            Self::XInput => DriverDomain::Input,
            Self::Virtio => DriverDomain::Storage,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Direct3D11 => "Direct3D 8/9/10/11",
            Self::Direct3D12 => "Direct3D 12",
            Self::OpenGl => "OpenGL",
            Self::Vulkan => "Vulkan",
            Self::WebGpu => "WebGPU (wgpu)",
            Self::Metal => "Apple Metal",
            Self::Virtio => "VirtIO Universal (GPU/Blk/Net/Snd/Input)",
            Self::Wasapi => "Windows WASAPI Audio",
            Self::AlsaPulse => "Linux ALSA / PulseAudio / PipeWire",
            Self::XInput => "Windows XInput / HID",
        }
    }
}

/// Cadeia de tradução recomendada pelo OmniDrivers para um host alvo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DriverStackPlan {
    pub domain: DriverDomain,
    pub source_api: SourceDriverApi,
    pub host_os: TargetOs,
    pub host_arch: CpuArch,
    pub translation_chain: Vec<String>,
    pub reference_projects: Vec<String>,
    pub native_passthrough: bool,
    pub notes: Vec<String>,
}

/// Planeja a cadeia de tradução de driver/API para rodar `api` em `(host_os, host_arch)`.
pub fn plan_driver_stack(
    api: SourceDriverApi,
    host_os: TargetOs,
    host_arch: CpuArch,
) -> DriverStackPlan {
    let mut chain = Vec::new();
    let mut refs = Vec::new();
    let mut notes = Vec::new();
    let mut native_passthrough = false;

    match api {
        SourceDriverApi::Direct3D11 => match host_os {
            TargetOs::Windows => {
                native_passthrough = true;
                chain.push("Direct3D 11 Driver WDDM Nativo".to_string());
            }
            TargetOs::Linux | TargetOs::FreeBsd => {
                chain.push("DXVK (D3D11 -> Vulkan)".to_string());
                chain.push(gpu_backend_note(host_os, host_arch));
                refs.extend(["doitsujin/dxvk".to_string(), "ValveSoftware/Proton".to_string()]);
                if matches!(host_arch, CpuArch::Aarch64 | CpuArch::Riscv64) {
                    notes.push("Em ARM64/RISC-V exige driver Vulkan nativo da GPU (Turnip/Panfrost/RADV) + Box64/FEX.".to_string());
                }
            }
            TargetOs::MacOs => {
                chain.push("DXVK / D3DMetal (D3D11 -> Vulkan/Metal)".to_string());
                chain.push("MoltenVK (Vulkan -> Apple Metal)".to_string());
                refs.extend(["doitsujin/dxvk".to_string(), "KhronosGroup/MoltenVK".to_string()]);
            }
            _ => {
                chain.push("wgpu (camada portátil alternativa)".to_string());
                refs.push("gfx-rs/wgpu".to_string());
            }
        },
        SourceDriverApi::Direct3D12 => match host_os {
            TargetOs::Windows => {
                native_passthrough = true;
                chain.push("Direct3D 12 WDDM Nativo".to_string());
            }
            TargetOs::Linux | TargetOs::FreeBsd => {
                chain.push("VKD3D-Proton (D3D12 -> Vulkan)".to_string());
                chain.push(gpu_backend_note(host_os, host_arch));
                refs.extend([
                    "HansKristian-Work/vkd3d-proton".to_string(),
                    "ValveSoftware/Proton".to_string(),
                ]);
            }
            TargetOs::MacOs => {
                chain.push("D3DMetal / VKD3D-Proton".to_string());
                chain.push("MoltenVK -> Metal".to_string());
                refs.push("KhronosGroup/MoltenVK".to_string());
            }
            _ => {
                chain.push("wgpu -> Backend Vulkan/WebGPU".to_string());
                refs.push("gfx-rs/wgpu".to_string());
            }
        },
        SourceDriverApi::OpenGl => {
            if host_os == TargetOs::Linux {
                chain.push("Mesa / Zink (OpenGL -> Vulkan)".to_string());
                refs.push("Mesa3D Zink".to_string());
                notes.push("Zink permite que hardware apenas-Vulkan execute OpenGL completo.".to_string());
            } else {
                native_passthrough = host_os == TargetOs::Windows;
                chain.push("OpenGL nativo ou ANGLE (GL ES -> Vulkan/DX11/Metal)".to_string());
                refs.push("google/angle".to_string());
            }
        }
        SourceDriverApi::Vulkan => match host_os {
            TargetOs::MacOs => {
                chain.push("MoltenVK (Vulkan -> Apple Metal)".to_string());
                refs.push("KhronosGroup/MoltenVK".to_string());
            }
            TargetOs::Wasi => {
                chain.push("wgpu WebGPU/WebGL2 bridge".to_string());
                refs.push("gfx-rs/wgpu".to_string());
            }
            _ => {
                native_passthrough = true;
                chain.push(gpu_backend_note(host_os, host_arch));
            }
        },
        SourceDriverApi::WebGpu => {
            native_passthrough = true;
            chain.push("wgpu (WebGPU unificado em Rust)".to_string());
            chain.push(match host_os {
                TargetOs::Windows => "DX12 / Vulkan".to_string(),
                TargetOs::MacOs => "Apple Metal".to_string(),
                TargetOs::Wasi => "WebGPU / WebGL2 do navegador".to_string(),
                _ => "Vulkan / OpenGL ES".to_string(),
            });
            refs.push("gfx-rs/wgpu".to_string());
        }
        SourceDriverApi::Metal => match host_os {
            TargetOs::MacOs => {
                native_passthrough = true;
                chain.push("Apple Metal Nativo".to_string());
            }
            _ => {
                chain.push("Camada conceitual gfx-rs/wgpu (não há tradutor universal de binário Metal no Windows/Linux)".to_string());
                refs.push("gfx-rs/wgpu".to_string());
                notes.push("Recompile aplicações usando `wgpu` para atingir DX12, Vulkan e Metal com o mesmo código Rust.".to_string());
            }
        },
        SourceDriverApi::Virtio => {
            chain.push("Driver Guest `virtio-drivers` (#![no_std] no RivaOS os-kernel)".to_string());
            chain.push("Backend Host `rust-vmm` (`vhost-device-gpu` / `virtio-snd` / `virtio-blk` / `virtio-net`)".to_string());
            refs.extend([
                "rcore-os/virtio-drivers".to_string(),
                "rust-vmm/vhost-device".to_string(),
            ]);
            notes.push("Padrão aberto ideal para fazer o microkernel do RivaOS rodar vídeo/disco/rede/som em QEMU e nuvem.".to_string());
        }
        SourceDriverApi::Wasapi => match host_os {
            TargetOs::Windows => {
                native_passthrough = true;
                chain.push("WASAPI Nativo".to_string());
            }
            TargetOs::Linux => {
                chain.push("Wine/Proton Pulse/ALSA Driver -> PipeWire".to_string());
                refs.extend(["ValveSoftware/Proton".to_string(), "RustAudio/cpal".to_string()]);
            }
            TargetOs::MacOs => {
                chain.push("Wine CoreAudio -> CoreAudio".to_string());
                refs.push("RustAudio/cpal".to_string());
            }
            _ => {
                chain.push("RustAudio/cpal abstraindo dispositivo de áudio".to_string());
                refs.push("RustAudio/cpal".to_string());
            }
        },
        SourceDriverApi::AlsaPulse => match host_os {
            TargetOs::Linux => {
                native_passthrough = true;
                chain.push("PipeWire / ALSA Nativo".to_string());
            }
            _ => {
                chain.push("WSL2 PulseAudio bridge ou `RustAudio/cpal`".to_string());
                refs.push("RustAudio/cpal".to_string());
            }
        },
        SourceDriverApi::XInput => match host_os {
            TargetOs::Windows => {
                native_passthrough = true;
                chain.push("XInput / Windows.Gaming.Input Nativo".to_string());
            }
            _ => {
                chain.push("Proton/Wine HID -> SDL3 / evdev / gilrs".to_string());
                refs.extend(["libsdl-org/SDL".to_string(), "Arvamer/gilrs".to_string()]);
            }
        },
    }

    DriverStackPlan {
        domain: api.domain(),
        source_api: api,
        host_os,
        host_arch,
        translation_chain: chain,
        reference_projects: refs,
        native_passthrough,
        notes,
    }
}

/// Retorna planos OmniDrivers para todas as APIs de referência em `(host_os, host_arch)`.
pub fn list_reference_stacks(host_os: TargetOs, host_arch: CpuArch) -> Vec<DriverStackPlan> {
    SourceDriverApi::all()
        .iter()
        .map(|&api| plan_driver_stack(api, host_os, host_arch))
        .collect()
}

fn gpu_backend_note(host_os: TargetOs, host_arch: CpuArch) -> String {
    match (host_os, host_arch) {
        (TargetOs::Linux, CpuArch::Aarch64) => "Vulkan ICD (Turnip/Panfrost/NVK ARM64)".to_string(),
        (TargetOs::Linux, CpuArch::Riscv64) => "Vulkan ICD (RADV/Lavapipe RISC-V 64)".to_string(),
        (TargetOs::Linux, _) => "Vulkan ICD (Mesa RADV/ANV ou NVIDIA)".to_string(),
        (TargetOs::Windows, _) => "Vulkan ICD nativo (GPU Windows)".to_string(),
        _ => "Vulkan / WebGPU Backend".to_string(),
    }
}
