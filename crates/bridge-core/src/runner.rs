use crate::model::{
    ArtifactInfo, BinaryFormat, CompatibilityPlan, CpuArch, ExecutionStrategy, HostEnvironment,
    LanguageKind, RuntimeKind, TargetOs,
};
use crate::planner::translate_windows_to_wsl_path;
use crate::prefix::{PrefixConfig, PrefixProfile};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Opções para preparar e executar um artefato em um prefixo isolado.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunOptions {
    pub prefix_id: String,
    pub args: Vec<String>,
    pub extra_env: Vec<(String, String)>,
    pub timeout_secs: u64,
    pub working_dir: Option<PathBuf>,
    pub profile: PrefixProfile,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            prefix_id: "default".to_string(),
            args: Vec::new(),
            extra_env: Vec::new(),
            timeout_secs: 30,
            working_dir: None,
            profile: PrefixProfile::Universal,
        }
    }
}

/// Passo individual de invocação (ex.: compilar depois executar).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommandStep {
    pub program: String,
    pub args: Vec<String>,
    pub description: String,
}

/// Especificação completa pronta para execução isolada em um prefixo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LaunchSpec {
    pub strategy: ExecutionStrategy,
    pub prefix_id: String,
    pub prefix_root: String,
    pub steps: Vec<CommandStep>,
    pub env: BTreeMap<String, String>,
    pub working_dir: String,
}

/// Resultado da execução real com captura de stdout, stderr e duração.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionResult {
    pub plan: CompatibilityPlan,
    pub launch: LaunchSpec,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
}

fn runtime_cmd(host: &HostEnvironment, kind: RuntimeKind, fallback: &str) -> String {
    host.path_of(kind)
        .map(ToString::to_string)
        .unwrap_or_else(|| fallback.to_string())
}

/// Constrói os comandos exatos e o ambiente isolado do prefixo sem ainda executar processos.
pub fn build_launch_spec(
    artifact: &ArtifactInfo,
    artifact_path: &Path,
    plan: &CompatibilityPlan,
    host: &HostEnvironment,
    prefix_cfg: &PrefixConfig,
    prefix_root: &Path,
    opts: &RunOptions,
) -> Result<LaunchSpec, String> {
    if !plan.feasible {
        let missing = if plan.missing_backends.is_empty() {
            "nenhum backend viável".to_string()
        } else {
            plan.missing_backends.join(", ")
        };
        return Err(format!(
            "Não há backend compatível disponível no host ({}) — faltando: {missing}",
            plan.strategy.label()
        ));
    }

    let mut env = BTreeMap::new();
    env.insert("RIVABRIDGE_PREFIX".to_string(), prefix_cfg.id.clone());
    env.insert(
        "RIVABRIDGE_PROFILE".to_string(),
        prefix_cfg.profile.label().to_string(),
    );
    env.insert(
        "RIVABRIDGE_TMP".to_string(),
        prefix_root.join("tmp").display().to_string(),
    );

    if matches!(
        plan.strategy,
        ExecutionStrategy::WineProton | ExecutionStrategy::Box64Wine | ExecutionStrategy::FexWine
    ) {
        env.insert(
            "WINEPREFIX".to_string(),
            prefix_root.display().to_string(),
        );
        if prefix_cfg.dxvk_enabled {
            env.insert("DXVK_HUD".to_string(), "compiler".to_string());
        }
    }

    for (k, v) in &prefix_cfg.env {
        env.insert(k.clone(), v.clone());
    }
    for (k, v) in &opts.extra_env {
        env.insert(k.clone(), v.clone());
    }

    let art_str = artifact_path.display().to_string();
    let work_dir = opts
        .working_dir
        .clone()
        .or_else(|| artifact_path.parent().map(PathBuf::from))
        .unwrap_or_else(|| prefix_root.join("home"));

    let mut steps = Vec::new();

    match plan.strategy {
        ExecutionStrategy::Native | ExecutionStrategy::Wow64 | ExecutionStrategy::Rosetta2 => {
            steps.push(CommandStep {
                program: art_str,
                args: opts.args.clone(),
                description: format!("Executar diretamente ({})", plan.strategy.label()),
            });
        }
        ExecutionStrategy::Wsl2 => {
            let wsl_bin = runtime_cmd(host, RuntimeKind::Wsl2, "wsl");
            let wsl_target =
                translate_windows_to_wsl_path(&art_str).unwrap_or_else(|| art_str.clone());
            let mut w_args = vec!["--".to_string()];
            if artifact.language == LanguageKind::Shell {
                w_args.push("bash".to_string());
                w_args.push(wsl_target);
            } else if matches!(artifact.arch, CpuArch::Aarch64 | CpuArch::Riscv64 | CpuArch::Arm)
                && host.arch == CpuArch::X86_64
            {
                let qemu = match artifact.arch {
                    CpuArch::Aarch64 => "qemu-aarch64-static",
                    CpuArch::Riscv64 => "qemu-riscv64-static",
                    _ => "qemu-arm-static",
                };
                w_args.push(qemu.to_string());
                w_args.push(wsl_target);
            } else {
                w_args.push(wsl_target);
            }
            w_args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: wsl_bin,
                args: w_args,
                description: "Executar via WSL2".to_string(),
            });
        }
        ExecutionStrategy::WineProton => {
            let (prog, mut args) = if host.has(RuntimeKind::Proton) {
                (runtime_cmd(host, RuntimeKind::Proton, "proton"), vec!["run".to_string(), art_str])
            } else {
                (runtime_cmd(host, RuntimeKind::Wine, "wine"), vec![art_str])
            };
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: prog,
                args,
                description: "Executar via Wine/Proton".to_string(),
            });
        }
        ExecutionStrategy::Box64Wine | ExecutionStrategy::FexWine => {
            let cpu_runner = if plan.strategy == ExecutionStrategy::Box64Wine {
                runtime_cmd(host, RuntimeKind::Box64, "box64")
            } else {
                runtime_cmd(host, RuntimeKind::Fex, "FEXInterpreter")
            };
            let wine_bin = runtime_cmd(host, RuntimeKind::Wine, "wine");
            let mut args = vec![wine_bin, art_str];
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: cpu_runner,
                args,
                description: format!("Executar via {}", plan.strategy.label()),
            });
        }
        ExecutionStrategy::Box64 | ExecutionStrategy::Fex => {
            let prog = if plan.strategy == ExecutionStrategy::Box64 {
                runtime_cmd(host, RuntimeKind::Box64, "box64")
            } else {
                runtime_cmd(host, RuntimeKind::Fex, "FEXInterpreter")
            };
            let mut args = vec![art_str];
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: prog,
                args,
                description: format!("Executar via {}", plan.strategy.label()),
            });
        }
        ExecutionStrategy::QemuUser => {
            let (qk, fallback) = match artifact.arch {
                CpuArch::X86_64 => (RuntimeKind::QemuX86_64, "qemu-x86_64-static"),
                CpuArch::Aarch64 => (RuntimeKind::QemuAarch64, "qemu-aarch64-static"),
                CpuArch::Riscv64 => (RuntimeKind::QemuRiscv64, "qemu-riscv64-static"),
                _ => (RuntimeKind::QemuX86_64, "qemu-user"),
            };
            let mut args = vec![art_str];
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: runtime_cmd(host, qk, fallback),
                args,
                description: "Executar via QEMU User-Mode".to_string(),
            });
        }
        ExecutionStrategy::Darling => {
            let mut args = vec!["shell".to_string(), art_str];
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: runtime_cmd(host, RuntimeKind::Darling, "darling"),
                args,
                description: "Executar via Darling".to_string(),
            });
        }
        ExecutionStrategy::WasiRuntime => {
            let (prog, fallback) = if host.has(RuntimeKind::Wasmtime) {
                (RuntimeKind::Wasmtime, "wasmtime")
            } else {
                (RuntimeKind::Wasmer, "wasmer")
            };
            let mut args = vec!["run".to_string(), art_str];
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: runtime_cmd(host, prog, fallback),
                args,
                description: "Executar módulo WASI".to_string(),
            });
        }
        ExecutionStrategy::EmbeddedWasm => {
            steps.push(CommandStep {
                program: "embedded:wasmi".to_string(),
                args: vec![art_str],
                description: "Executar módulo WASM na VM embutida wasmi".to_string(),
            });
        }
        ExecutionStrategy::Jvm => {
            let java_bin = runtime_cmd(host, RuntimeKind::Java, "java");
            let mut args = if artifact.format == BinaryFormat::JvmJar {
                vec!["-jar".to_string(), art_str]
            } else {
                vec![art_str]
            };
            args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: java_bin,
                args,
                description: "Executar via JVM".to_string(),
            });
        }
        ExecutionStrategy::Interpreter => {
            let (prog, mut base_args) = match artifact.language {
                LanguageKind::Python => (runtime_cmd(host, RuntimeKind::Python, "python"), vec![art_str]),
                LanguageKind::JavaScript => (runtime_cmd(host, RuntimeKind::Node, "node"), vec![art_str]),
                LanguageKind::Lua => (runtime_cmd(host, RuntimeKind::Lua, "lua"), vec![art_str]),
                LanguageKind::PowerShell => (
                    runtime_cmd(host, RuntimeKind::PowerShell, "powershell"),
                    vec![
                        "-NoProfile".to_string(),
                        "-ExecutionPolicy".to_string(),
                        "Bypass".to_string(),
                        "-File".to_string(),
                        art_str,
                    ],
                ),
                LanguageKind::Shell => (runtime_cmd(host, RuntimeKind::Bash, "bash"), vec![art_str]),
                LanguageKind::Batch => ("cmd".to_string(), vec!["/C".to_string(), art_str]),
                _ => return Err("Linguagem sem interpretador configurado.".to_string()),
            };
            base_args.extend(opts.args.clone());
            steps.push(CommandStep {
                program: prog,
                args: base_args,
                description: format!("Interpretar ({})", artifact.language.label()),
            });
        }
        ExecutionStrategy::CompileAndRun => {
            let stem = artifact_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("bridge_app");
            let exe_suffix = if host.os == TargetOs::Windows { ".exe" } else { "" };
            let compiled_out = prefix_root.join("tmp").join(format!("{stem}_{}{exe_suffix}", prefix_cfg.id));
            let compiled_str = compiled_out.display().to_string();

            match artifact.language {
                LanguageKind::Rust => {
                    steps.push(CommandStep {
                        program: runtime_cmd(host, RuntimeKind::Rustc, "rustc"),
                        args: vec![art_str, "-o".to_string(), compiled_str.clone()],
                        description: "Compilar Rust com rustc para o prefixo".to_string(),
                    });
                    steps.push(CommandStep {
                        program: compiled_str,
                        args: opts.args.clone(),
                        description: "Executar binário Rust compilado".to_string(),
                    });
                }
                LanguageKind::C | LanguageKind::Cpp => {
                    let compiler = if host.has(RuntimeKind::Gcc) {
                        runtime_cmd(host, RuntimeKind::Gcc, "gcc")
                    } else {
                        runtime_cmd(host, RuntimeKind::Clang, "clang")
                    };
                    steps.push(CommandStep {
                        program: compiler,
                        args: vec![art_str, "-o".to_string(), compiled_str.clone()],
                        description: format!("Compilar {} no prefixo", artifact.language.label()),
                    });
                    steps.push(CommandStep {
                        program: compiled_str,
                        args: opts.args.clone(),
                        description: "Executar binário C/C++ compilado".to_string(),
                    });
                }
                LanguageKind::Go => {
                    let mut args = vec!["run".to_string(), art_str];
                    args.extend(opts.args.clone());
                    steps.push(CommandStep {
                        program: runtime_cmd(host, RuntimeKind::Go, "go"),
                        args,
                        description: "Executar via go run".to_string(),
                    });
                }
                LanguageKind::TypeScript => {
                    let mut args = vec!["--experimental-strip-types".to_string(), art_str];
                    args.extend(opts.args.clone());
                    steps.push(CommandStep {
                        program: runtime_cmd(host, RuntimeKind::Node, "node"),
                        args,
                        description: "Executar TypeScript no Node.js".to_string(),
                    });
                }
                LanguageKind::Zig => {
                    let mut args = vec!["run".to_string(), art_str, "--".to_string()];
                    args.extend(opts.args.clone());
                    steps.push(CommandStep {
                        program: runtime_cmd(host, RuntimeKind::Zig, "zig"),
                        args,
                        description: "Executar via zig run".to_string(),
                    });
                }
                LanguageKind::CSharp => {
                    let mut args = vec!["run".to_string(), "--project".to_string(), art_str];
                    args.extend(opts.args.clone());
                    steps.push(CommandStep {
                        program: runtime_cmd(host, RuntimeKind::Dotnet, "dotnet"),
                        args,
                        description: "Executar projeto .NET".to_string(),
                    });
                }
                _ => return Err("Compilação automática ainda não implementada para esta linguagem.".to_string()),
            }
        }
        ExecutionStrategy::MissingBackend | ExecutionStrategy::Unsupported => {
            return Err("Estratégia não executável.".to_string());
        }
    }

    Ok(LaunchSpec {
        strategy: plan.strategy,
        prefix_id: prefix_cfg.id.clone(),
        prefix_root: prefix_root.display().to_string(),
        steps,
        env,
        working_dir: work_dir.display().to_string(),
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn execute_artifact(
    artifact_path: &Path,
    manager: &crate::prefix::PrefixManager,
    opts: &RunOptions,
) -> Result<ExecutionResult, String> {
    use crate::doctor::detect_host_environment;
    use crate::inspect::inspect_file;
    use crate::planner::plan_execution;
    use crate::prefix::{now_unix_secs, RunLogEntry};
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::thread;
    use std::time::{Duration, Instant};

    let artifact = inspect_file(artifact_path)?;
    let host = detect_host_environment();
    let plan = plan_execution(&artifact, &host);
    let (prefix_cfg, prefix_root) = manager.create_or_load(&opts.prefix_id, opts.profile)?;
    let launch = build_launch_spec(
        &artifact,
        artifact_path,
        &plan,
        &host,
        &prefix_cfg,
        &prefix_root,
        opts,
    )?;

    let started = Instant::now();
    if launch.strategy == ExecutionStrategy::EmbeddedWasm {
        let mut wasi_args = vec![artifact_path.display().to_string()];
        wasi_args.extend(opts.args.clone());
        let wasi_env: Vec<(String, String)> =
            launch.env.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let w_res = crate::wasm_runtime::run_wasm_file(
            artifact_path,
            &crate::wasm_runtime::WasmRunOptions {
                func_name: None,
                int_args: Vec::new(),
                wasi_args,
                wasi_env,
                fuel_limit: 5_000_000,
            },
        );
        let duration_ms = started.elapsed().as_millis() as u64;
        return match w_res {
            Ok(out) => {
                let mut text_out = out.stdout;
                if !out.return_values.is_empty() {
                    if !text_out.is_empty() && !text_out.ends_with('\n') {
                        text_out.push('\n');
                    }
                    text_out.push_str(&format!("retorno: {}\n", out.return_values.join(", ")));
                }
                let ok = out.exit_code == 0;
                let _ = manager.append_run_log(
                    &prefix_cfg.id,
                    RunLogEntry {
                        timestamp_unix_secs: now_unix_secs(),
                        artifact: artifact_path.display().to_string(),
                        strategy: launch.strategy,
                        exit_code: Some(out.exit_code),
                        timed_out: false,
                        duration_ms,
                    },
                );
                Ok(ExecutionResult {
                    plan,
                    launch,
                    success: ok,
                    exit_code: Some(out.exit_code),
                    timed_out: false,
                    duration_ms,
                    stdout: text_out,
                    stderr: out.stderr,
                })
            }
            Err(err) => {
                let _ = manager.append_run_log(
                    &prefix_cfg.id,
                    RunLogEntry {
                        timestamp_unix_secs: now_unix_secs(),
                        artifact: artifact_path.display().to_string(),
                        strategy: launch.strategy,
                        exit_code: Some(1),
                        timed_out: false,
                        duration_ms,
                    },
                );
                Ok(ExecutionResult {
                    plan,
                    launch,
                    success: false,
                    exit_code: Some(1),
                    timed_out: false,
                    duration_ms,
                    stdout: String::new(),
                    stderr: err,
                })
            }
        };
    }

    let timeout = Duration::from_secs(opts.timeout_secs.max(1));
    let mut full_stdout = String::new();
    let mut full_stderr = String::new();
    let mut final_code: Option<i32> = None;
    let mut timed_out = false;
    let mut all_ok = true;

    for step in &launch.steps {
        let mut cmd = Command::new(&step.program);
        cmd.args(&step.args)
            .current_dir(&launch.working_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in &launch.env {
            cmd.env(k, v);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Falha ao iniciar '{}': {e}", step.program))?;

        let mut out_pipe = child.stdout.take();
        let mut err_pipe = child.stderr.take();

        let out_thread = thread::spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            if let Some(ref mut p) = out_pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        });
        let err_thread = thread::spawn(move || -> Vec<u8> {
            let mut buf = Vec::new();
            if let Some(ref mut p) = err_pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        });

        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {
                    if started.elapsed() >= timeout {
                        timed_out = true;
                        let _ = child.kill();
                        let _ = child.wait();
                        break None;
                    }
                    thread::sleep(Duration::from_millis(15));
                }
                Err(_) => break None,
            }
        };

        let step_out = out_thread.join().unwrap_or_default();
        let step_err = err_thread.join().unwrap_or_default();
        full_stdout.push_str(&String::from_utf8_lossy(&step_out));
        full_stderr.push_str(&String::from_utf8_lossy(&step_err));

        if timed_out {
            all_ok = false;
            final_code = None;
            break;
        }

        match status {
            Some(st) => {
                final_code = st.code();
                if !st.success() {
                    all_ok = false;
                    break;
                }
            }
            None => {
                all_ok = false;
                final_code = None;
                break;
            }
        }
    }

    let duration_ms = started.elapsed().as_millis() as u64;
    let _ = manager.append_run_log(
        &prefix_cfg.id,
        RunLogEntry {
            timestamp_unix_secs: now_unix_secs(),
            artifact: artifact_path.display().to_string(),
            strategy: launch.strategy,
            exit_code: final_code,
            timed_out,
            duration_ms,
        },
    );

    Ok(ExecutionResult {
        plan,
        launch,
        success: all_ok,
        exit_code: final_code,
        timed_out,
        duration_ms,
        stdout: full_stdout,
        stderr: full_stderr,
    })
}

#[cfg(target_arch = "wasm32")]
pub fn execute_artifact(
    _artifact_path: &Path,
    _manager: &crate::prefix::PrefixManager,
    _opts: &RunOptions,
) -> Result<ExecutionResult, String> {
    Err("Execução de processos nativos indisponível no sandbox WASM; use Desktop ou CLI.".to_string())
}
