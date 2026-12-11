use crate::model::{
    ArtifactInfo, BinaryFormat, CompatibilityPlan, CpuArch, ExecutionStrategy, HostEnvironment,
    LanguageKind, RuntimeKind, Subsystem, TargetOs,
};

/// Converte um caminho Windows (`C:\pasta\app`) para o formato WSL2 (`/mnt/c/pasta/app`).
pub fn translate_windows_to_wsl_path(win_path: &str) -> Option<String> {
    let trimmed = win_path.trim().trim_matches('"');
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = trimmed[2..].replace('\\', "/");
        if rest.is_empty() || rest == "/" {
            return Some(format!("/mnt/{drive}"));
        }
        return Some(format!("/mnt/{drive}{rest}"));
    }
    None
}

/// Converte um caminho WSL2 (`/mnt/c/pasta/app`) para o formato Windows (`C:\pasta\app`).
pub fn translate_wsl_to_windows_path(wsl_path: &str) -> Option<String> {
    let trimmed = wsl_path.trim().trim_matches('"');
    let rest = trimmed.strip_prefix("/mnt/")?;
    let mut chars = rest.chars();
    let drive = chars.next()?;
    if !drive.is_ascii_alphabetic() {
        return None;
    }
    let tail: String = chars.collect();
    if tail.is_empty() {
        return Some(format!("{}:\\", drive.to_ascii_uppercase()));
    }
    if !tail.starts_with('/') {
        return None;
    }
    let win_tail = tail.replace('/', "\\");
    Some(format!("{}:{win_tail}", drive.to_ascii_uppercase()))
}

/// Converte um caminho POSIX (`/home/user/app.exe`) para unidade Z: do Wine/Proton (`Z:\home\user\app.exe`).
pub fn translate_posix_to_wine_path(posix_path: &str) -> String {
    let trimmed = posix_path.trim().trim_matches('"');
    if trimmed.len() >= 2 && trimmed.as_bytes()[0].is_ascii_alphabetic() && trimmed.as_bytes()[1] == b':' {
        return trimmed.replace('/', "\\");
    }
    let rel = trimmed.trim_start_matches('/').replace('/', "\\");
    if rel.is_empty() {
        "Z:\\".to_string()
    } else {
        format!("Z:\\{rel}")
    }
}

/// Planeja como executar ou traduzir `artifact` dentro de `host`.
pub fn plan_execution(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    match artifact.format {
        BinaryFormat::Pe => plan_pe(artifact, host),
        BinaryFormat::Elf => plan_elf(artifact, host),
        BinaryFormat::MachO | BinaryFormat::MachOFat => plan_macho(artifact, host),
        BinaryFormat::WasmCore | BinaryFormat::WasmComponent => plan_wasm(artifact, host),
        BinaryFormat::JvmJar | BinaryFormat::JvmClass => plan_jvm(artifact, host),
        BinaryFormat::AndroidApk => plan_apk(artifact, host),
        BinaryFormat::Script | BinaryFormat::SourceCode => plan_language(artifact, host),
        BinaryFormat::Unknown => CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::Unsupported,
            feasible: false,
            translation_layers: Vec::new(),
            command_preview: None,
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: vec![
                "Formato binário ou extensão não reconhecida automaticamente.".to_string(),
            ],
        },
    }
}

fn plan_pe(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    let mut layers = Vec::new();
    let mut notes = Vec::new();
    let mut required_env = Vec::new();
    let mut missing = Vec::new();

    if artifact.target_os == TargetOs::BareMetal {
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::Unsupported,
            feasible: false,
            translation_layers: vec!["Firmware EFI / Bare-Metal".to_string()],
            command_preview: None,
            required_env,
            missing_backends: vec!["QEMU System / OVMF".to_string()],
            notes: vec!["Binário EFI exige ambiente de firmware (QEMU full-system ou placa física).".to_string()],
        };
    }

    if host.os == TargetOs::Windows {
        if artifact.arch == host.arch || artifact.arch == CpuArch::Unknown {
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::Native,
                feasible: true,
                translation_layers: vec!["Win32/NT Nativo".to_string()],
                command_preview: Some(format!("\"{}\"", artifact.name)),
                required_env,
                missing_backends: missing,
                notes: vec!["Mesma arquitetura e sistema operacional do host.".to_string()],
            };
        }
        if (host.arch == CpuArch::X86_64 && artifact.arch == CpuArch::X86)
            || (host.arch == CpuArch::Aarch64
                && matches!(artifact.arch, CpuArch::X86 | CpuArch::X86_64))
        {
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::Wow64,
                feasible: true,
                translation_layers: vec!["WOW64 / Windows Translation".to_string()],
                command_preview: Some(format!("\"{}\"", artifact.name)),
                required_env,
                missing_backends: missing,
                notes: vec!["Windows executa esta arquitetura via subsistema WOW64.".to_string()],
            };
        }
    }

    if matches!(host.os, TargetOs::Linux | TargetOs::MacOs | TargetOs::FreeBsd) {
        let same_x86 = matches!(host.arch, CpuArch::X86_64 | CpuArch::X86)
            && matches!(artifact.arch, CpuArch::X86_64 | CpuArch::X86);
        let same_arm64 = host.arch == CpuArch::Aarch64 && artifact.arch == CpuArch::Aarch64;

        if same_x86 || same_arm64 {
            let wine_or_proton = if host.has(RuntimeKind::Proton) {
                Some(("Proton", format!("proton run \"{}\"", artifact.name)))
            } else if host.has(RuntimeKind::Wine) {
                Some(("Wine", format!("wine \"{}\"", artifact.name)))
            } else {
                None
            };

            if let Some((runner, cmd)) = wine_or_proton {
                layers.push(format!("{runner} (Win32 API -> POSIX)"));
                if artifact.subsystem == Subsystem::Gui {
                    layers.push("DXVK / VKD3D-Proton (Direct3D -> Vulkan recomendado)".to_string());
                }
                required_env.push(("WINEPREFIX".to_string(), "~/.rivabridge/prefixes/default".to_string()));
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::WineProton,
                    feasible: true,
                    translation_layers: layers,
                    command_preview: Some(cmd),
                    required_env,
                    missing_backends: missing,
                    notes: vec!["Camada estilo Steam Proton pronta para prefixo isolado.".to_string()],
                };
            }

            missing.push("Wine ou Proton".to_string());
            notes.push("Instale `wine` ou `proton` para traduzir chamadas Win32 para este host POSIX.".to_string());
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::MissingBackend,
                feasible: false,
                translation_layers: vec!["Necessita Wine/Proton".to_string()],
                command_preview: None,
                required_env,
                missing_backends: missing,
                notes,
            };
        }

        // Host ARM64 / RISC-V 64 tentando rodar PE x86/x86_64
        if matches!(host.arch, CpuArch::Aarch64 | CpuArch::Riscv64 | CpuArch::Arm)
            && matches!(artifact.arch, CpuArch::X86 | CpuArch::X86_64)
        {
            if host.has(RuntimeKind::Box64) && host.has(RuntimeKind::Wine) {
                layers.push("Box64 (x86_64 -> CPU host)".to_string());
                layers.push("Wine (Win32 API -> Linux)".to_string());
                required_env.push(("WINEPREFIX".to_string(), "~/.rivabridge/prefixes/default".to_string()));
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::Box64Wine,
                    feasible: true,
                    translation_layers: layers,
                    command_preview: Some(format!("box64 wine \"{}\"", artifact.name)),
                    required_env,
                    missing_backends: missing,
                    notes: vec!["Execução híbrida x86_64 Win32 em arquitetura não-x86.".to_string()],
                };
            }
            if host.has(RuntimeKind::Fex) && host.has(RuntimeKind::Wine) {
                layers.push("FEX-Emu (x86/x86_64 -> ARM64)".to_string());
                layers.push("Wine (Win32 API -> Linux)".to_string());
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::FexWine,
                    feasible: true,
                    translation_layers: layers,
                    command_preview: Some(format!("FEXInterpreter wine \"{}\"", artifact.name)),
                    required_env,
                    missing_backends: missing,
                    notes: vec!["Execução híbrida FEX-Emu + Wine.".to_string()],
                };
            }

            if !host.has(RuntimeKind::Box64) && !host.has(RuntimeKind::Fex) {
                missing.push("Box64 ou FEX-Emu".to_string());
            }
            if !host.has(RuntimeKind::Wine) {
                missing.push("Wine".to_string());
            }
            notes.push("Em ARM64/RISC-V é necessário combinar tradutor de CPU (Box64/FEX) com Wine.".to_string());
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::MissingBackend,
                feasible: false,
                translation_layers: vec!["Box64/FEX + Wine".to_string()],
                command_preview: None,
                required_env,
                missing_backends: missing,
                notes,
            };
        }
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::Unsupported,
        feasible: false,
        translation_layers: Vec::new(),
        command_preview: None,
        required_env,
        missing_backends: vec!["Wine / Proton / VM compatível".to_string()],
        notes: vec!["Combinação PE/arquitetura sem backend disponível no host.".to_string()],
    }
}

fn plan_elf(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    if host.os == TargetOs::Linux && (artifact.arch == host.arch || artifact.arch == CpuArch::Unknown) {
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::Native,
            feasible: true,
            translation_layers: vec!["ELF / POSIX Nativo".to_string()],
            command_preview: Some(format!("\"{}\"", artifact.name)),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: vec!["Binário Linux nativo para a arquitetura atual.".to_string()],
        };
    }

    if host.os == TargetOs::Windows {
        if host.has(RuntimeKind::Wsl2) {
            let wsl_path = translate_windows_to_wsl_path(&artifact.name)
                .unwrap_or_else(|| artifact.name.clone());
            let mut layers = vec!["WSL2 (Kernel Linux no Windows)".to_string()];
            let cmd = if matches!(artifact.arch, CpuArch::Aarch64 | CpuArch::Riscv64 | CpuArch::Arm)
                && host.arch == CpuArch::X86_64
            {
                let qemu_bin = match artifact.arch {
                    CpuArch::Aarch64 => "qemu-aarch64-static",
                    CpuArch::Riscv64 => "qemu-riscv64-static",
                    _ => "qemu-arm-static",
                };
                layers.push(format!("{qemu_bin} dentro do WSL2 (multi-arquitetura)"));
                format!("wsl -- {qemu_bin} \"{wsl_path}\"")
            } else {
                format!("wsl -- \"{wsl_path}\"")
            };
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::Wsl2,
                feasible: true,
                translation_layers: layers,
                command_preview: Some(cmd),
                required_env: Vec::new(),
                missing_backends: Vec::new(),
                notes: vec!["Se o ELF for bare-metal sem Linux user-space, execute em QEMU full-system.".to_string()],
            };
        }
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::MissingBackend,
            feasible: false,
            translation_layers: vec!["WSL2".to_string()],
            command_preview: None,
            required_env: Vec::new(),
            missing_backends: vec!["WSL2 (`wsl --install`)".to_string()],
            notes: vec!["Binários ELF no Windows requerem WSL2 ou VM Linux.".to_string()],
        };
    }

    // Linux de arquitetura diferente (ex.: x86_64 em ARM64/RISC-V ou RISC-V em x86_64)
    if host.os == TargetOs::Linux {
        if matches!(artifact.arch, CpuArch::X86_64 | CpuArch::X86)
            && matches!(host.arch, CpuArch::Aarch64 | CpuArch::Riscv64)
        {
            if host.has(RuntimeKind::Box64) {
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::Box64,
                    feasible: true,
                    translation_layers: vec!["Box64 (tradução JIT x86_64 -> host)".to_string()],
                    command_preview: Some(format!("box64 \"{}\"", artifact.name)),
                    required_env: Vec::new(),
                    missing_backends: Vec::new(),
                    notes: vec!["Tradução rápida com bibliotecas nativas do sistema.".to_string()],
                };
            }
            if host.has(RuntimeKind::Fex) {
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::Fex,
                    feasible: true,
                    translation_layers: vec!["FEX-Emu".to_string()],
                    command_preview: Some(format!("FEXInterpreter \"{}\"", artifact.name)),
                    required_env: Vec::new(),
                    missing_backends: Vec::new(),
                    notes: Vec::new(),
                };
            }
        }

        let (qemu_kind, qemu_bin) = match artifact.arch {
            CpuArch::X86_64 => (Some(RuntimeKind::QemuX86_64), "qemu-x86_64-static"),
            CpuArch::Aarch64 => (Some(RuntimeKind::QemuAarch64), "qemu-aarch64-static"),
            CpuArch::Riscv64 => (Some(RuntimeKind::QemuRiscv64), "qemu-riscv64-static"),
            _ => (None, "qemu-user"),
        };

        if let Some(qk) = qemu_kind {
            if host.has(qk) {
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::QemuUser,
                    feasible: true,
                    translation_layers: vec![format!("QEMU User-Mode ({qemu_bin})")],
                    command_preview: Some(format!("{qemu_bin} \"{}\"", artifact.name)),
                    required_env: Vec::new(),
                    missing_backends: Vec::new(),
                    notes: vec!["Para ELF dinâmico, passe `-L /sysroot` se necessário.".to_string()],
                };
            }
        }

        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::MissingBackend,
            feasible: false,
            translation_layers: vec![format!("Emulador CPU para {}", artifact.arch.label())],
            command_preview: None,
            required_env: Vec::new(),
            missing_backends: vec![qemu_bin.to_string()],
            notes: vec![format!(
                "Instale `{qemu_bin}` (ou Box64/FEX se x86_64) para rodar este ELF em {}.",
                host.arch.label()
            )],
        };
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::Unsupported,
        feasible: false,
        translation_layers: Vec::new(),
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: vec!["Container / VM Linux".to_string()],
        notes: vec!["Use um container Docker/Podman Linux ou VM neste sistema.".to_string()],
    }
}

fn plan_macho(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    if host.os == TargetOs::MacOs {
        let supports_native = artifact.arch == CpuArch::Universal
            || artifact.arch == host.arch
            || artifact.extra_arches.contains(&host.arch);
        if supports_native {
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::Native,
                feasible: true,
                translation_layers: vec!["Darwin / Mach-O Nativo".to_string()],
                command_preview: Some(format!("\"{}\"", artifact.name)),
                required_env: Vec::new(),
                missing_backends: Vec::new(),
                notes: Vec::new(),
            };
        }
        if host.arch == CpuArch::Aarch64 && artifact.arch == CpuArch::X86_64 {
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::Rosetta2,
                feasible: true,
                translation_layers: vec!["Apple Rosetta 2 (x86_64 -> ARM64)".to_string()],
                command_preview: Some(format!("\"{}\"", artifact.name)),
                required_env: Vec::new(),
                missing_backends: Vec::new(),
                notes: vec!["Executado no macOS Apple Silicon via Rosetta 2.".to_string()],
            };
        }
    }

    if host.os == TargetOs::Linux && host.arch == CpuArch::X86_64 {
        if host.has(RuntimeKind::Darling) {
            return CompatibilityPlan {
                artifact: artifact.clone(),
                host_os: host.os,
                host_arch: host.arch,
                strategy: ExecutionStrategy::Darling,
                feasible: true,
                translation_layers: vec!["Darling (Mach-O / Darwin API -> Linux)".to_string()],
                command_preview: Some(format!("darling shell \"{}\"", artifact.name)),
                required_env: Vec::new(),
                missing_backends: Vec::new(),
                notes: vec!["Darling suporta principalmente CLI macOS (GUI Cocoa ainda limitada).".to_string()],
            };
        }
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::MissingBackend,
            feasible: false,
            translation_layers: vec!["Darling".to_string()],
            command_preview: None,
            required_env: Vec::new(),
            missing_backends: vec!["darling".to_string()],
            notes: vec!["No Linux x86_64, instale o Darling para rodar binários Mach-O CLI.".to_string()],
        };
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::Unsupported,
        feasible: false,
        translation_layers: Vec::new(),
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: Vec::new(),
        notes: vec![
            "Binários Mach-O dependem de syscalls Mach/XNU e frameworks Apple; fora do macOS/Darling, recompile o fonte para WASI ou formato nativo.".to_string(),
        ],
    }
}

fn plan_wasm(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    let runtime = if host.has(RuntimeKind::Wasmtime) {
        Some(("Wasmtime", format!("wasmtime run \"{}\"", artifact.name)))
    } else if host.has(RuntimeKind::Wasmer) {
        Some(("Wasmer", format!("wasmer run \"{}\"", artifact.name)))
    } else {
        None
    };

    if let Some((label, cmd)) = runtime {
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::WasiRuntime,
            feasible: true,
            translation_layers: vec![format!("{label} (WASM/WASI universal -> {})", host.arch.label())],
            command_preview: Some(cmd),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: vec!["Portátil entre Windows, Linux, macOS, ARM e RISC-V sem recompilar.".to_string()],
        };
    }

    if artifact.format == BinaryFormat::WasmCore {
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::EmbeddedWasm,
            feasible: true,
            translation_layers: vec![
                "Wasmi Embutido (WASM/WASI Preview 1 em Rust puro)".to_string(),
            ],
            command_preview: Some(format!("riva-bridge wasm \"{}\"", artifact.name)),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: vec![
                "Executa diretamente na VM WebAssembly embutida sem exigir wasmtime externo.".to_string(),
            ],
        };
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::MissingBackend,
        feasible: false,
        translation_layers: vec!["Runtime WASI Preview 2 (wasmtime)".to_string()],
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: vec!["wasmtime".to_string()],
        notes: vec![
            "Módulos WASI Component Model (preview2) requerem `wasmtime` instalado no host."
                .to_string(),
        ],
    }
}

fn plan_jvm(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    if host.has(RuntimeKind::Java) {
        let cmd = if artifact.format == BinaryFormat::JvmJar {
            format!("java -jar \"{}\"", artifact.name)
        } else {
            format!("java \"{}\"", artifact.name)
        };
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::Jvm,
            feasible: true,
            translation_layers: vec!["Java Virtual Machine (portátil)".to_string()],
            command_preview: Some(cmd),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: Vec::new(),
        };
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::MissingBackend,
        feasible: false,
        translation_layers: vec!["JVM".to_string()],
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: vec!["java".to_string()],
        notes: vec!["Instale OpenJDK / Java para executar pacotes .jar/.class em qualquer sistema.".to_string()],
    }
}

fn plan_apk(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    let hint = if host.os == TargetOs::Linux {
        "Instale Waydroid (`waydroid app install`) para rodar apps Android nativamente no Linux."
    } else if host.os == TargetOs::Windows {
        "Use Windows Subsystem for Android / Android Emulator para executar APKs."
    } else {
        "Use Android Emulator para executar APKs neste host."
    };
    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::MissingBackend,
        feasible: false,
        translation_layers: vec!["Container/Runtime Android (ART + Binder)".to_string()],
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: vec!["Waydroid / Android Emulator".to_string()],
        notes: vec![hint.to_string()],
    }
}

fn plan_language(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    let (needed, strategy, cmd_fn): (RuntimeKind, ExecutionStrategy, fn(&str) -> String) =
        match artifact.language {
            LanguageKind::Python => (RuntimeKind::Python, ExecutionStrategy::Interpreter, |p| {
                format!("python \"{p}\"")
            }),
            LanguageKind::JavaScript => (RuntimeKind::Node, ExecutionStrategy::Interpreter, |p| {
                format!("node \"{p}\"")
            }),
            LanguageKind::TypeScript => (RuntimeKind::Node, ExecutionStrategy::CompileAndRun, |p| {
                format!("node --experimental-strip-types \"{p}\"")
            }),
            LanguageKind::Lua => (RuntimeKind::Lua, ExecutionStrategy::Interpreter, |p| {
                format!("lua \"{p}\"")
            }),
            LanguageKind::PowerShell => (
                RuntimeKind::PowerShell,
                ExecutionStrategy::Interpreter,
                |p| format!("pwsh -File \"{p}\""),
            ),
            LanguageKind::Shell => {
                if host.os == TargetOs::Windows {
                    return plan_shell_on_windows(artifact, host);
                }
                (RuntimeKind::Bash, ExecutionStrategy::Interpreter, |p| {
                    format!("bash \"{p}\"")
                })
            }
            LanguageKind::Batch => {
                if host.os == TargetOs::Windows {
                    return CompatibilityPlan {
                        artifact: artifact.clone(),
                        host_os: host.os,
                        host_arch: host.arch,
                        strategy: ExecutionStrategy::Interpreter,
                        feasible: true,
                        translation_layers: vec!["Prompt cmd.exe nativo".to_string()],
                        command_preview: Some(format!("cmd /C \"{}\"", artifact.name)),
                        required_env: Vec::new(),
                        missing_backends: Vec::new(),
                        notes: Vec::new(),
                    };
                }
                if host.has(RuntimeKind::Wine) {
                    return CompatibilityPlan {
                        artifact: artifact.clone(),
                        host_os: host.os,
                        host_arch: host.arch,
                        strategy: ExecutionStrategy::WineProton,
                        feasible: true,
                        translation_layers: vec!["Wine cmd".to_string()],
                        command_preview: Some(format!("wine cmd /C \"{}\"", artifact.name)),
                        required_env: Vec::new(),
                        missing_backends: Vec::new(),
                        notes: Vec::new(),
                    };
                }
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::MissingBackend,
                    feasible: false,
                    translation_layers: vec!["Wine".to_string()],
                    command_preview: None,
                    required_env: Vec::new(),
                    missing_backends: vec!["wine".to_string()],
                    notes: vec!["Scripts .bat/.cmd fora do Windows precisam do Wine ou portabilidade para .sh.".to_string()],
                };
            }
            LanguageKind::Rust => (RuntimeKind::Rustc, ExecutionStrategy::CompileAndRun, |p| {
                format!("rustc \"{p}\" && ./app")
            }),
            LanguageKind::C => (RuntimeKind::Gcc, ExecutionStrategy::CompileAndRun, |p| {
                format!("gcc \"{p}\" -o app && ./app")
            }),
            LanguageKind::Cpp => (RuntimeKind::Clang, ExecutionStrategy::CompileAndRun, |p| {
                format!("clang++ \"{p}\" -o app && ./app")
            }),
            LanguageKind::Go => (RuntimeKind::Go, ExecutionStrategy::CompileAndRun, |p| {
                format!("go run \"{p}\"")
            }),
            LanguageKind::Java => (RuntimeKind::Java, ExecutionStrategy::Jvm, |p| {
                format!("java \"{p}\"")
            }),
            LanguageKind::CSharp => (RuntimeKind::Dotnet, ExecutionStrategy::CompileAndRun, |p| {
                format!("dotnet run \"{p}\"")
            }),
            LanguageKind::Zig => (RuntimeKind::Zig, ExecutionStrategy::CompileAndRun, |p| {
                format!("zig run \"{p}\"")
            }),
            _ => {
                return CompatibilityPlan {
                    artifact: artifact.clone(),
                    host_os: host.os,
                    host_arch: host.arch,
                    strategy: ExecutionStrategy::Unsupported,
                    feasible: false,
                    translation_layers: Vec::new(),
                    command_preview: None,
                    required_env: Vec::new(),
                    missing_backends: Vec::new(),
                    notes: vec![format!("Linguagem '{}' ainda sem executor mapeado.", artifact.language.label())],
                };
            }
        };

    // Fallback especial para C/C++: aceitar tanto gcc quanto clang
    let has_c_compiler = matches!(artifact.language, LanguageKind::C | LanguageKind::Cpp)
        && (host.has(RuntimeKind::Gcc) || host.has(RuntimeKind::Clang));

    if host.has(needed) || has_c_compiler {
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy,
            feasible: true,
            translation_layers: vec![format!("{} ({})", needed.display_name(), artifact.language.label())],
            command_preview: Some(cmd_fn(&artifact.name)),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: vec!["Linguagem suportada diretamente pelo toolchain detectado.".to_string()],
        };
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::MissingBackend,
        feasible: false,
        translation_layers: vec![needed.display_name().to_string()],
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: vec![needed.display_name().to_string()],
        notes: vec![format!(
            "Instale '{}' no PATH para executar/compilar {}.",
            needed.display_name(),
            artifact.language.label()
        )],
    }
}

fn plan_shell_on_windows(artifact: &ArtifactInfo, host: &HostEnvironment) -> CompatibilityPlan {
    if host.has(RuntimeKind::Wsl2) {
        let wsl_path = translate_windows_to_wsl_path(&artifact.name)
            .unwrap_or_else(|| artifact.name.clone());
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::Wsl2,
            feasible: true,
            translation_layers: vec!["WSL2 -> bash".to_string()],
            command_preview: Some(format!("wsl -- bash \"{wsl_path}\"")),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: Vec::new(),
        };
    }
    if host.has(RuntimeKind::Bash) {
        return CompatibilityPlan {
            artifact: artifact.clone(),
            host_os: host.os,
            host_arch: host.arch,
            strategy: ExecutionStrategy::Interpreter,
            feasible: true,
            translation_layers: vec!["Git Bash / POSIX sh".to_string()],
            command_preview: Some(format!("bash \"{}\"", artifact.name)),
            required_env: Vec::new(),
            missing_backends: Vec::new(),
            notes: Vec::new(),
        };
    }

    CompatibilityPlan {
        artifact: artifact.clone(),
        host_os: host.os,
        host_arch: host.arch,
        strategy: ExecutionStrategy::MissingBackend,
        feasible: false,
        translation_layers: vec!["WSL2 ou Bash".to_string()],
        command_preview: None,
        required_env: Vec::new(),
        missing_backends: vec!["wsl / bash".to_string()],
        notes: vec!["Instale WSL2 ou Git Bash para rodar scripts .sh no Windows.".to_string()],
    }
}
