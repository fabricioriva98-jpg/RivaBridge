use crate::model::{CpuArch, HostEnvironment, RuntimeKind, RuntimeStatus, TargetOs};
use std::path::PathBuf;

/// Detecta o sistema operacional, arquitetura e runtimes instalados no host atual.
pub fn detect_host_environment() -> HostEnvironment {
    let paths: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|raw| std::env::split_paths(&raw).collect())
        .unwrap_or_default();

    let os = TargetOs::current();
    let mut runtimes = vec![RuntimeStatus {
        kind: RuntimeKind::Native,
        name: RuntimeKind::Native.display_name().to_string(),
        available: true,
        path: None,
        category: RuntimeKind::Native.category().to_string(),
    }];

    for &kind in RuntimeKind::all_probeable() {
        let found = find_first_executable(&paths, kind.probe_executables(), os == TargetOs::Windows);
        runtimes.push(RuntimeStatus {
            kind,
            name: kind.display_name().to_string(),
            available: found.is_some(),
            path: found,
            category: kind.category().to_string(),
        });
    }

    HostEnvironment {
        os,
        arch: CpuArch::current(),
        runtimes,
    }
}

/// Constrói um ambiente simulado para testes e planejamento cross-platform.
pub fn simulated_host(
    os: TargetOs,
    arch: CpuArch,
    available_runtimes: &[RuntimeKind],
) -> HostEnvironment {
    let mut runtimes = vec![RuntimeStatus {
        kind: RuntimeKind::Native,
        name: RuntimeKind::Native.display_name().to_string(),
        available: true,
        path: None,
        category: RuntimeKind::Native.category().to_string(),
    }];

    for &kind in RuntimeKind::all_probeable() {
        let available = available_runtimes.contains(&kind);
        runtimes.push(RuntimeStatus {
            kind,
            name: kind.display_name().to_string(),
            available,
            path: available.then(|| format!("/simulated/{}", kind.probe_executables()[0])),
            category: kind.category().to_string(),
        });
    }

    HostEnvironment { os, arch, runtimes }
}

fn find_first_executable(
    paths: &[PathBuf],
    names: &[&str],
    is_windows: bool,
) -> Option<String> {
    for dir in paths {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate.display().to_string());
            }
            if is_windows {
                for ext in [".exe", ".cmd", ".bat"] {
                    let with_ext = dir.join(format!("{name}{ext}"));
                    if with_ext.is_file() {
                        return Some(with_ext.display().to_string());
                    }
                }
            }
        }
    }
    None
}
