use crate::model::{
    ArtifactInfo, BinaryFormat, CpuArch, LanguageKind, Subsystem, TargetOs,
};
use std::fs::File;
use std::io::Read;
use std::path::Path;

const INSPECT_HEAD_LIMIT: usize = 65_536;

/// Inspeciona um arquivo no disco lendo apenas o cabeçalho inicial (até 64 KB).
pub fn inspect_file(path: &Path) -> Result<ArtifactInfo, String> {
    let mut file = File::open(path)
        .map_err(|e| format!("Não foi possível abrir '{}': {e}", path.display()))?;
    let mut buf = vec![0u8; INSPECT_HEAD_LIMIT];
    let n = file
        .read(&mut buf)
        .map_err(|e| format!("Falha ao ler '{}': {e}", path.display()))?;
    buf.truncate(n);
    Ok(inspect_bytes(&path.display().to_string(), &buf))
}

/// Inspeciona os bytes iniciais e o nome/extensão para identificar plataforma, CPU e linguagem.
pub fn inspect_bytes(name_or_path: &str, bytes: &[u8]) -> ArtifactInfo {
    if bytes.starts_with(b"MZ") {
        if let Some(info) = parse_pe(name_or_path, bytes) {
            return info;
        }
    }

    if bytes.starts_with(b"\x7fELF") {
        if let Some(info) = parse_elf(name_or_path, bytes) {
            return info;
        }
    }

    if bytes.starts_with(b"\x00asm") && bytes.len() >= 8 {
        return parse_wasm(name_or_path, bytes);
    }

    if bytes.len() >= 8 {
        let magic = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        match magic {
            0xCAFE_BABE => {
                if let Some(info) = parse_cafebabe(name_or_path, bytes) {
                    return info;
                }
            }
            0xFEED_FACE | 0xCEFA_EDFE | 0xFEED_FACF | 0xCFFA_EDFE => {
                if let Some(info) = parse_macho(name_or_path, bytes, magic) {
                    return info;
                }
            }
            _ => {}
        }
    }

    if bytes.starts_with(b"PK\x03\x04") {
        return parse_zip_container(name_or_path, bytes);
    }

    inspect_text_or_extension(name_or_path, bytes)
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let s = bytes.get(off..off + 2)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let s = bytes.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_u16_any(bytes: &[u8], off: usize, le: bool) -> Option<u16> {
    let s = bytes.get(off..off + 2)?;
    Some(if le {
        u16::from_le_bytes([s[0], s[1]])
    } else {
        u16::from_be_bytes([s[0], s[1]])
    })
}

fn read_u32_any(bytes: &[u8], off: usize, le: bool) -> Option<u32> {
    let s = bytes.get(off..off + 4)?;
    Some(if le {
        u32::from_le_bytes([s[0], s[1], s[2], s[3]])
    } else {
        u32::from_be_bytes([s[0], s[1], s[2], s[3]])
    })
}

fn parse_pe(name: &str, bytes: &[u8]) -> Option<ArtifactInfo> {
    let pe_off = read_u32_le(bytes, 0x3C)? as usize;
    if bytes.get(pe_off..pe_off + 4)? != b"PE\0\0" {
        return None;
    }

    let coff = pe_off + 4;
    let machine = read_u16_le(bytes, coff)?;
    let opt_size = read_u16_le(bytes, coff + 16)? as usize;
    let characteristics = read_u16_le(bytes, coff + 18)?;

    let arch = match machine {
        0x014C => CpuArch::X86,
        0x8664 => CpuArch::X86_64,
        0xAA64 => CpuArch::Aarch64,
        0x01C0 | 0x01C4 => CpuArch::Arm,
        0x5064 => CpuArch::Riscv64,
        0x5032 => CpuArch::Riscv32,
        _ => CpuArch::Unknown,
    };

    let opt = coff + 20;
    let mut is_64 = None;
    let mut subsystem = if (characteristics & 0x2000) != 0 {
        Subsystem::Library
    } else {
        Subsystem::Unknown
    };

    if opt_size >= 2 {
        if let Some(opt_magic) = read_u16_le(bytes, opt) {
            is_64 = match opt_magic {
                0x010B => Some(false),
                0x020B => Some(true),
                _ => None,
            };
        }
    }

    if subsystem != Subsystem::Library && opt_size >= 70 {
        if let Some(sub_code) = read_u16_le(bytes, opt + 68) {
            subsystem = match sub_code {
                2 => Subsystem::Gui,
                3 => Subsystem::Console,
                10..=13 => Subsystem::Efi,
                _ => Subsystem::Unknown,
            };
        }
    }

    let target_os = if subsystem == Subsystem::Efi {
        TargetOs::BareMetal
    } else {
        TargetOs::Windows
    };

    let details = vec![
        format!("COFF machine=0x{machine:04X}"),
        format!("Subsistema: {}", subsystem.label()),
    ];

    Some(ArtifactInfo {
        name: name.to_string(),
        format: BinaryFormat::Pe,
        target_os,
        arch,
        extra_arches: Vec::new(),
        language: LanguageKind::NativeBinary,
        subsystem,
        is_64bit: is_64,
        is_dynamic: Some((characteristics & 0x2000) != 0),
        shebang: None,
        details,
    })
}

fn parse_elf(name: &str, bytes: &[u8]) -> Option<ArtifactInfo> {
    if bytes.len() < 24 {
        return None;
    }
    let ei_class = bytes[4];
    let ei_data = bytes[5];
    let ei_osabi = bytes[7];
    let le = ei_data != 2;
    let is_64 = match ei_class {
        1 => Some(false),
        2 => Some(true),
        _ => None,
    };

    let e_type = read_u16_any(bytes, 16, le)?;
    let e_machine = read_u16_any(bytes, 18, le)?;

    let arch = match e_machine {
        0x03 => CpuArch::X86,
        0x3E => CpuArch::X86_64,
        0x28 => CpuArch::Arm,
        0xB7 => CpuArch::Aarch64,
        0xF3 => {
            if is_64 == Some(true) {
                CpuArch::Riscv64
            } else {
                CpuArch::Riscv32
            }
        }
        _ => CpuArch::Unknown,
    };

    let target_os = match ei_osabi {
        9 => TargetOs::FreeBsd,
        0 | 3 => TargetOs::Linux,
        _ => TargetOs::Linux,
    };

    let subsystem = match e_type {
        2 | 3 => Subsystem::Console,
        _ => Subsystem::Unknown,
    };

    let has_pt_interp = contains_bytes(bytes, b"/lib/ld-")
        || contains_bytes(bytes, b"/lib64/ld-")
        || contains_bytes(bytes, b"ld-musl");

    let mut details = vec![
        format!("ELF e_machine=0x{e_machine:02X}, e_type={e_type}"),
        format!(
            "Ligação: {}",
            if has_pt_interp {
                "dinâmica (PT_INTERP detectado)"
            } else {
                "estática ou bare-metal"
            }
        ),
    ];
    if ei_osabi != 0 {
        details.push(format!("EI_OSABI={ei_osabi}"));
    }

    Some(ArtifactInfo {
        name: name.to_string(),
        format: BinaryFormat::Elf,
        target_os,
        arch,
        extra_arches: Vec::new(),
        language: LanguageKind::NativeBinary,
        subsystem,
        is_64bit: is_64,
        is_dynamic: Some(has_pt_interp),
        shebang: None,
        details,
    })
}

fn macho_cputype_to_arch(cputype: u32) -> CpuArch {
    match cputype {
        0x0100_0007 => CpuArch::X86_64,
        0x0100_000C => CpuArch::Aarch64,
        0x0000_0007 => CpuArch::X86,
        0x0000_000C => CpuArch::Arm,
        _ => CpuArch::Unknown,
    }
}

fn parse_macho(name: &str, bytes: &[u8], magic: u32) -> Option<ArtifactInfo> {
    let le = matches!(magic, 0xCEFA_EDFE | 0xCFFA_EDFE);
    let is_64 = matches!(magic, 0xFEED_FACF | 0xCFFA_EDFE);
    let cputype = read_u32_any(bytes, 4, le)?;
    let arch = macho_cputype_to_arch(cputype);
    let filetype = read_u32_any(bytes, 12, le).unwrap_or(0);
    let subsystem = match filetype {
        6 => Subsystem::Library,
        2 => Subsystem::Console,
        _ => Subsystem::Unknown,
    };

    Some(ArtifactInfo {
        name: name.to_string(),
        format: BinaryFormat::MachO,
        target_os: TargetOs::MacOs,
        arch,
        extra_arches: Vec::new(),
        language: LanguageKind::NativeBinary,
        subsystem,
        is_64bit: Some(is_64),
        is_dynamic: None,
        shebang: None,
        details: vec![format!("Mach-O cputype=0x{cputype:08X}")],
    })
}

fn parse_cafebabe(name: &str, bytes: &[u8]) -> Option<ArtifactInfo> {
    let second_u32 = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    // Java .class usa major version (>= 45, ex. 52..68); Fat Mach-O tem nfat_arch pequeno (1..16).
    let lower_ext = extension_lower(name);
    let looks_like_java = lower_ext.as_deref() == Some("class") || second_u32 >= 45;
    if looks_like_java {
        let minor = u16::from_be_bytes([bytes[4], bytes[5]]);
        let major = u16::from_be_bytes([bytes[6], bytes[7]]);
        return Some(ArtifactInfo {
            name: name.to_string(),
            format: BinaryFormat::JvmClass,
            target_os: TargetOs::Any,
            arch: CpuArch::Any,
            extra_arches: Vec::new(),
            language: LanguageKind::Java,
            subsystem: Subsystem::Console,
            is_64bit: None,
            is_dynamic: Some(true),
            shebang: None,
            details: vec![format!("Java classfile versão {major}.{minor}")],
        });
    }

    let nfat = second_u32 as usize;
    let mut arches = Vec::new();
    for idx in 0..nfat.min(16) {
        let entry_off = 8 + idx * 20;
        if let Some(chunk) = bytes.get(entry_off..entry_off + 4) {
            let cpu = u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let mapped = macho_cputype_to_arch(cpu);
            if mapped != CpuArch::Unknown && !arches.contains(&mapped) {
                arches.push(mapped);
            }
        }
    }

    let primary = if arches.len() > 1 {
        CpuArch::Universal
    } else {
        arches.first().copied().unwrap_or(CpuArch::Universal)
    };

    Some(ArtifactInfo {
        name: name.to_string(),
        format: BinaryFormat::MachOFat,
        target_os: TargetOs::MacOs,
        arch: primary,
        extra_arches: arches.clone(),
        language: LanguageKind::NativeBinary,
        subsystem: Subsystem::Console,
        is_64bit: Some(true),
        is_dynamic: None,
        shebang: None,
        details: vec![format!("Mach-O Universal Fat ({nfat} slice(s))")],
    })
}

fn parse_wasm(name: &str, bytes: &[u8]) -> ArtifactInfo {
    let ver = [bytes[4], bytes[5], bytes[6], bytes[7]];
    let is_component = ver == [0x0D, 0x00, 0x01, 0x00];
    let format = if is_component {
        BinaryFormat::WasmComponent
    } else {
        BinaryFormat::WasmCore
    };

    ArtifactInfo {
        name: name.to_string(),
        format,
        target_os: TargetOs::Wasi,
        arch: CpuArch::Wasm32,
        extra_arches: Vec::new(),
        language: LanguageKind::WebAssembly,
        subsystem: Subsystem::Console,
        is_64bit: Some(false),
        is_dynamic: Some(false),
        shebang: None,
        details: vec![if is_component {
            "WASI Component Model (preview2 / multi-linguagem)".to_string()
        } else {
            "Módulo WebAssembly Core v1".to_string()
        }],
    }
}

fn parse_zip_container(name: &str, bytes: &[u8]) -> ArtifactInfo {
    let ext = extension_lower(name);
    let is_apk =
        ext.as_deref() == Some("apk") || contains_bytes(bytes, b"AndroidManifest.xml");
    if is_apk {
        return ArtifactInfo {
            name: name.to_string(),
            format: BinaryFormat::AndroidApk,
            target_os: TargetOs::Android,
            arch: CpuArch::Any,
            extra_arches: Vec::new(),
            language: LanguageKind::Java,
            subsystem: Subsystem::Gui,
            is_64bit: None,
            is_dynamic: Some(true),
            shebang: None,
            details: vec!["Pacote Android APK detectado".to_string()],
        };
    }

    let is_jar = ext.as_deref() == Some("jar")
        || contains_bytes(bytes, b"META-INF/MANIFEST.MF")
        || contains_bytes(bytes, b".class");
    if is_jar {
        return ArtifactInfo {
            name: name.to_string(),
            format: BinaryFormat::JvmJar,
            target_os: TargetOs::Any,
            arch: CpuArch::Any,
            extra_arches: Vec::new(),
            language: LanguageKind::Java,
            subsystem: Subsystem::Console,
            is_64bit: None,
            is_dynamic: Some(true),
            shebang: None,
            details: vec!["Arquivo Java JAR executável pela JVM".to_string()],
        };
    }

    inspect_text_or_extension(name, bytes)
}

fn inspect_text_or_extension(name: &str, bytes: &[u8]) -> ArtifactInfo {
    let shebang = extract_shebang(bytes);
    let ext = extension_lower(name);

    let (mut format, mut lang, mut os) = match ext.as_deref() {
        Some("rs") => (BinaryFormat::SourceCode, LanguageKind::Rust, TargetOs::Any),
        Some("c") | Some("h") => (BinaryFormat::SourceCode, LanguageKind::C, TargetOs::Any),
        Some("cpp") | Some("cc") | Some("cxx") | Some("hpp") => {
            (BinaryFormat::SourceCode, LanguageKind::Cpp, TargetOs::Any)
        }
        Some("py") | Some("pyw") => (BinaryFormat::Script, LanguageKind::Python, TargetOs::Any),
        Some("js") | Some("mjs") | Some("cjs") => {
            (BinaryFormat::Script, LanguageKind::JavaScript, TargetOs::Any)
        }
        Some("ts") | Some("tsx") => {
            (BinaryFormat::SourceCode, LanguageKind::TypeScript, TargetOs::Any)
        }
        Some("go") => (BinaryFormat::SourceCode, LanguageKind::Go, TargetOs::Any),
        Some("java") => (BinaryFormat::SourceCode, LanguageKind::Java, TargetOs::Any),
        Some("cs") => (BinaryFormat::SourceCode, LanguageKind::CSharp, TargetOs::Any),
        Some("zig") => (BinaryFormat::SourceCode, LanguageKind::Zig, TargetOs::Any),
        Some("lua") => (BinaryFormat::Script, LanguageKind::Lua, TargetOs::Any),
        Some("sh") | Some("bash") | Some("zsh") => {
            (BinaryFormat::Script, LanguageKind::Shell, TargetOs::Linux)
        }
        Some("ps1") => (
            BinaryFormat::Script,
            LanguageKind::PowerShell,
            TargetOs::Any,
        ),
        Some("bat") | Some("cmd") => {
            (BinaryFormat::Script, LanguageKind::Batch, TargetOs::Windows)
        }
        Some("rb") => (BinaryFormat::Script, LanguageKind::Ruby, TargetOs::Any),
        Some("php") => (BinaryFormat::Script, LanguageKind::Php, TargetOs::Any),
        Some("dll") | Some("so") | Some("dylib") => {
            (BinaryFormat::Unknown, LanguageKind::NativeBinary, TargetOs::Unknown)
        }
        _ => (BinaryFormat::Unknown, LanguageKind::Unknown, TargetOs::Unknown),
    };

    if let Some(ref sb) = shebang {
        let lower = sb.to_ascii_lowercase();
        format = BinaryFormat::Script;
        if lower.contains("python") {
            lang = LanguageKind::Python;
            os = TargetOs::Any;
        } else if lower.contains("node") || lower.contains("deno") || lower.contains("bun") {
            lang = LanguageKind::JavaScript;
            os = TargetOs::Any;
        } else if lower.contains("bash") || lower.contains("/sh") {
            lang = LanguageKind::Shell;
            os = TargetOs::Linux;
        } else if lower.contains("pwsh") {
            lang = LanguageKind::PowerShell;
            os = TargetOs::Any;
        } else if lower.contains("lua") {
            lang = LanguageKind::Lua;
            os = TargetOs::Any;
        } else if lower.contains("ruby") {
            lang = LanguageKind::Ruby;
            os = TargetOs::Any;
        }
    }

    let mut details = Vec::new();
    if let Some(ref sb) = shebang {
        details.push(format!("Shebang: {sb}"));
    }
    if let Some(ref e) = ext {
        details.push(format!("Extensão: .{e}"));
    }

    ArtifactInfo {
        name: name.to_string(),
        format,
        target_os: os,
        arch: CpuArch::Any,
        extra_arches: Vec::new(),
        language: lang,
        subsystem: Subsystem::Console,
        is_64bit: None,
        is_dynamic: None,
        shebang,
        details,
    }
}

fn extract_shebang(bytes: &[u8]) -> Option<String> {
    if !bytes.starts_with(b"#!") {
        return None;
    }
    let end = bytes
        .iter()
        .position(|&b| b == b'\n' || b == b'\r')
        .unwrap_or(bytes.len())
        .min(256);
    let text = std::str::from_utf8(&bytes[..end]).ok()?.trim();
    Some(text.to_string())
}

fn extension_lower(name: &str) -> Option<String> {
    Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}
