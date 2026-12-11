use serde::{Deserialize, Serialize};

/// Sistema operacional alvo de um artefato ou do host atual.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TargetOs {
    Windows,
    Linux,
    MacOs,
    Android,
    Wasi,
    FreeBsd,
    BareMetal,
    Any,
    Unknown,
}

impl TargetOs {
    pub fn current() -> Self {
        match std::env::consts::OS {
            "windows" => Self::Windows,
            "linux" => Self::Linux,
            "macos" => Self::MacOs,
            "android" => Self::Android,
            "freebsd" => Self::FreeBsd,
            _ => Self::Unknown,
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "windows" | "win" | "win32" | "win64" => Some(Self::Windows),
            "linux" | "gnu" => Some(Self::Linux),
            "macos" | "darwin" | "osx" | "mac" => Some(Self::MacOs),
            "android" => Some(Self::Android),
            "wasi" | "wasm" => Some(Self::Wasi),
            "freebsd" | "bsd" => Some(Self::FreeBsd),
            "baremetal" | "bare_metal" | "none" => Some(Self::BareMetal),
            "any" => Some(Self::Any),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::Linux => "Linux",
            Self::MacOs => "macOS",
            Self::Android => "Android",
            Self::Wasi => "WebAssembly / WASI",
            Self::FreeBsd => "FreeBSD",
            Self::BareMetal => "Bare-Metal (#![no_std])",
            Self::Any => "Multiplataforma",
            Self::Unknown => "Desconhecido",
        }
    }
}

/// Arquitetura de CPU de um artefato ou do host.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CpuArch {
    X86,
    X86_64,
    Arm,
    Aarch64,
    Riscv32,
    Riscv64,
    Wasm32,
    Universal,
    Any,
    Unknown,
}

impl CpuArch {
    pub fn current() -> Self {
        match std::env::consts::ARCH {
            "x86" => Self::X86,
            "x86_64" => Self::X86_64,
            "arm" => Self::Arm,
            "aarch64" => Self::Aarch64,
            "riscv32" => Self::Riscv32,
            "riscv64" => Self::Riscv64,
            "wasm32" => Self::Wasm32,
            _ => Self::Unknown,
        }
    }

    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "x86" | "i386" | "i686" => Some(Self::X86),
            "x86_64" | "amd64" | "x64" => Some(Self::X86_64),
            "arm" | "armv7" | "arm32" => Some(Self::Arm),
            "aarch64" | "arm64" => Some(Self::Aarch64),
            "riscv32" | "rv32" => Some(Self::Riscv32),
            "riscv64" | "rv64" => Some(Self::Riscv64),
            "wasm32" | "wasm" => Some(Self::Wasm32),
            "universal" | "fat" => Some(Self::Universal),
            "any" => Some(Self::Any),
            "unknown" => Some(Self::Unknown),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::X86 => "x86 (32-bit)",
            Self::X86_64 => "x86_64",
            Self::Arm => "ARM32",
            Self::Aarch64 => "ARM64 (aarch64)",
            Self::Riscv32 => "RISC-V 32",
            Self::Riscv64 => "RISC-V 64",
            Self::Wasm32 => "WASM32",
            Self::Universal => "Universal (Multi-Arch)",
            Self::Any => "Independente de CPU",
            Self::Unknown => "Desconhecida",
        }
    }
}

/// Formato de binário, pacote ou código-fonte inspecionado.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BinaryFormat {
    Pe,
    Elf,
    MachO,
    MachOFat,
    WasmCore,
    WasmComponent,
    JvmJar,
    JvmClass,
    AndroidApk,
    Script,
    SourceCode,
    Unknown,
}

impl BinaryFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pe => "PE / PE32+ (Windows)",
            Self::Elf => "ELF (Linux / BSD / Bare-Metal)",
            Self::MachO => "Mach-O (macOS)",
            Self::MachOFat => "Mach-O Universal Fat",
            Self::WasmCore => "WebAssembly Core (.wasm)",
            Self::WasmComponent => "WebAssembly Component Model (WASI 0.2)",
            Self::JvmJar => "JAR (Java Archive)",
            Self::JvmClass => "JVM Bytecode (.class)",
            Self::AndroidApk => "APK (Android Package)",
            Self::Script => "Script Executável",
            Self::SourceCode => "Código-Fonte",
            Self::Unknown => "Desconhecido",
        }
    }
}

/// Linguagem ou ecossistema identificado no artefato.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LanguageKind {
    NativeBinary,
    WebAssembly,
    Rust,
    C,
    Cpp,
    Python,
    JavaScript,
    TypeScript,
    Go,
    Java,
    CSharp,
    Zig,
    Lua,
    Shell,
    PowerShell,
    Batch,
    Ruby,
    Php,
    Unknown,
}

impl LanguageKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::NativeBinary => "Binário Nativo",
            Self::WebAssembly => "WebAssembly",
            Self::Rust => "Rust",
            Self::C => "C",
            Self::Cpp => "C++",
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Go => "Go",
            Self::Java => "Java / JVM",
            Self::CSharp => "C# / .NET",
            Self::Zig => "Zig",
            Self::Lua => "Lua",
            Self::Shell => "Shell (POSIX/Bash)",
            Self::PowerShell => "PowerShell",
            Self::Batch => "Batch (cmd)",
            Self::Ruby => "Ruby",
            Self::Php => "PHP",
            Self::Unknown => "Desconhecida",
        }
    }
}

/// Subsistema de execução detectado em binários.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Subsystem {
    Console,
    Gui,
    Library,
    Efi,
    Unknown,
}

impl Subsystem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Console => "Console / CLI",
            Self::Gui => "Interface Gráfica (GUI)",
            Self::Library => "Biblioteca Dinâmica",
            Self::Efi => "EFI / Firmware",
            Self::Unknown => "N/A",
        }
    }
}

/// Runtimes, tradutores, emuladores e compiladores sondados no host.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeKind {
    Native,
    Wsl2,
    Wine,
    Proton,
    Box64,
    Fex,
    QemuX86_64,
    QemuAarch64,
    QemuRiscv64,
    Darling,
    Wasmtime,
    Wasmer,
    Python,
    Node,
    Java,
    Dotnet,
    Rustc,
    Cargo,
    Go,
    Gcc,
    Clang,
    Zig,
    Lua,
    PowerShell,
    Bash,
}

impl RuntimeKind {
    pub fn all_probeable() -> &'static [Self] {
        &[
            Self::Wsl2,
            Self::Wine,
            Self::Proton,
            Self::Box64,
            Self::Fex,
            Self::QemuX86_64,
            Self::QemuAarch64,
            Self::QemuRiscv64,
            Self::Darling,
            Self::Wasmtime,
            Self::Wasmer,
            Self::Python,
            Self::Node,
            Self::Java,
            Self::Dotnet,
            Self::Rustc,
            Self::Cargo,
            Self::Go,
            Self::Gcc,
            Self::Clang,
            Self::Zig,
            Self::Lua,
            Self::PowerShell,
            Self::Bash,
        ]
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Native => "Kernel Nativo",
            Self::Wsl2 => "WSL2",
            Self::Wine => "Wine",
            Self::Proton => "Proton",
            Self::Box64 => "Box64",
            Self::Fex => "FEX-Emu",
            Self::QemuX86_64 => "QEMU User (x86_64)",
            Self::QemuAarch64 => "QEMU User (aarch64)",
            Self::QemuRiscv64 => "QEMU User (riscv64)",
            Self::Darling => "Darling",
            Self::Wasmtime => "Wasmtime",
            Self::Wasmer => "Wasmer",
            Self::Python => "Python",
            Self::Node => "Node.js",
            Self::Java => "Java (JVM)",
            Self::Dotnet => ".NET SDK/Runtime",
            Self::Rustc => "rustc",
            Self::Cargo => "Cargo",
            Self::Go => "Go",
            Self::Gcc => "GCC",
            Self::Clang => "Clang",
            Self::Zig => "Zig",
            Self::Lua => "Lua",
            Self::PowerShell => "PowerShell",
            Self::Bash => "Bash",
        }
    }

    pub fn category(self) -> &'static str {
        match self {
            Self::Native | Self::Wsl2 | Self::Wine | Self::Proton | Self::Darling => "compat_so",
            Self::Box64
            | Self::Fex
            | Self::QemuX86_64
            | Self::QemuAarch64
            | Self::QemuRiscv64 => "emulacao_cpu",
            Self::Wasmtime | Self::Wasmer => "wasm_wasi",
            _ => "linguagem",
        }
    }

    pub fn probe_executables(self) -> &'static [&'static str] {
        match self {
            Self::Native => &[],
            Self::Wsl2 => &["wsl"],
            Self::Wine => &["wine", "wine64"],
            Self::Proton => &["proton"],
            Self::Box64 => &["box64"],
            Self::Fex => &["FEXInterpreter", "fex-interpreter"],
            Self::QemuX86_64 => &["qemu-x86_64-static", "qemu-x86_64"],
            Self::QemuAarch64 => &["qemu-aarch64-static", "qemu-aarch64"],
            Self::QemuRiscv64 => &["qemu-riscv64-static", "qemu-riscv64"],
            Self::Darling => &["darling"],
            Self::Wasmtime => &["wasmtime"],
            Self::Wasmer => &["wasmer"],
            Self::Python => &["python3", "python"],
            Self::Node => &["node"],
            Self::Java => &["java"],
            Self::Dotnet => &["dotnet"],
            Self::Rustc => &["rustc"],
            Self::Cargo => &["cargo"],
            Self::Go => &["go"],
            Self::Gcc => &["gcc"],
            Self::Clang => &["clang"],
            Self::Zig => &["zig"],
            Self::Lua => &["lua", "luajit"],
            Self::PowerShell => &["pwsh", "powershell"],
            Self::Bash => &["bash", "sh"],
        }
    }
}

/// Estratégia planejada para traduzir/executar um artefato no host.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStrategy {
    Native,
    Wow64,
    Wsl2,
    WineProton,
    Box64Wine,
    FexWine,
    Box64,
    Fex,
    QemuUser,
    Rosetta2,
    Darling,
    WasiRuntime,
    EmbeddedWasm,
    Jvm,
    Interpreter,
    CompileAndRun,
    MissingBackend,
    Unsupported,
}

impl ExecutionStrategy {
    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Execução Nativa Direta",
            Self::Wow64 => "Compatibilidade WOW64 (x86 em x86_64)",
            Self::Wsl2 => "Subsistema Linux (WSL2)",
            Self::WineProton => "Camada Wine / Proton",
            Self::Box64Wine => "Tradução CPU Box64 + Wine/Proton",
            Self::FexWine => "Tradução CPU FEX-Emu + Wine/Proton",
            Self::Box64 => "Tradução CPU Box64 (user-mode)",
            Self::Fex => "Tradução CPU FEX-Emu (user-mode)",
            Self::QemuUser => "Emulação QEMU User-Mode",
            Self::Rosetta2 => "Tradução Apple Rosetta 2",
            Self::Darling => "Camada Darling (macOS em Linux)",
            Self::WasiRuntime => "Runtime Universal WebAssembly / WASI",
            Self::EmbeddedWasm => "Runtime WASM/WASI Embutido (wasmi)",
            Self::Jvm => "Máquina Virtual Java (JVM)",
            Self::Interpreter => "Interpretador da Linguagem",
            Self::CompileAndRun => "Compilar e Executar no Host",
            Self::MissingBackend => "Backend Necessário Ausente no Host",
            Self::Unsupported => "Combinação Sem Camada Viável",
        }
    }
}

/// Resultado da inspeção de um binário, pacote ou script.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ArtifactInfo {
    pub name: String,
    pub format: BinaryFormat,
    pub target_os: TargetOs,
    pub arch: CpuArch,
    pub extra_arches: Vec<CpuArch>,
    pub language: LanguageKind,
    pub subsystem: Subsystem,
    pub is_64bit: Option<bool>,
    pub is_dynamic: Option<bool>,
    pub shebang: Option<String>,
    pub details: Vec<String>,
}

/// Status de um runtime detectado no ambiente atual.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeStatus {
    pub kind: RuntimeKind,
    pub name: String,
    pub available: bool,
    pub path: Option<String>,
    pub category: String,
}

/// Snapshot do ambiente de execução do host.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HostEnvironment {
    pub os: TargetOs,
    pub arch: CpuArch,
    pub runtimes: Vec<RuntimeStatus>,
}

impl HostEnvironment {
    pub fn has(&self, kind: RuntimeKind) -> bool {
        if kind == RuntimeKind::Native {
            return true;
        }
        self.runtimes.iter().any(|r| r.kind == kind && r.available)
    }

    pub fn path_of(&self, kind: RuntimeKind) -> Option<&str> {
        self.runtimes
            .iter()
            .find(|r| r.kind == kind && r.available)
            .and_then(|r| r.path.as_deref())
    }
}

/// Plano de compatibilidade gerado para um par (artefato, host).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompatibilityPlan {
    pub artifact: ArtifactInfo,
    pub host_os: TargetOs,
    pub host_arch: CpuArch,
    pub strategy: ExecutionStrategy,
    pub feasible: bool,
    pub translation_layers: Vec<String>,
    pub command_preview: Option<String>,
    pub required_env: Vec<(String, String)>,
    pub missing_backends: Vec<String>,
    pub notes: Vec<String>,
}
