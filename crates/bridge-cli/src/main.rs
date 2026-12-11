use bridge_core::doctor::{detect_host_environment, simulated_host};
use bridge_core::drivers::{list_reference_stacks, plan_driver_stack, DriverStackPlan, SourceDriverApi};
use bridge_core::inspect::{inspect_bytes, inspect_file};
use bridge_core::model::{
    ArtifactInfo, CompatibilityPlan, CpuArch, HostEnvironment, LanguageKind, RuntimeKind, TargetOs,
};
use bridge_core::planner::plan_execution;
use bridge_core::polyglot::{compile_rust_to_wasm, translate_source};
use bridge_core::prefix::{PrefixConfig, PrefixManager, PrefixProfile};
use bridge_core::runner::{execute_artifact, ExecutionResult, RunOptions};
use bridge_core::wasm_runtime::{run_wasm_file, WasmRunOptions};
use bridge_core::BRIDGE_VERSION;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrefixSubCmd {
    List {
        base_dir: Option<PathBuf>,
        json: bool,
    },
    Create {
        id: String,
        profile: PrefixProfile,
        env: Vec<(String, String)>,
        base_dir: Option<PathBuf>,
        json: bool,
    },
    Info {
        id: String,
        base_dir: Option<PathBuf>,
        json: bool,
    },
    SetEnv {
        id: String,
        key: String,
        value: String,
        base_dir: Option<PathBuf>,
        json: bool,
    },
    Remove {
        id: String,
        base_dir: Option<PathBuf>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliCmd {
    Help,
    Version,
    SelfTest,
    Doctor {
        json: bool,
    },
    Inspect {
        path: PathBuf,
        json: bool,
    },
    Plan {
        path: PathBuf,
        target_os: Option<TargetOs>,
        target_arch: Option<CpuArch>,
        json: bool,
    },
    Run {
        path: PathBuf,
        prefix_id: String,
        profile: PrefixProfile,
        timeout_secs: u64,
        env: Vec<(String, String)>,
        base_dir: Option<PathBuf>,
        args: Vec<String>,
        json: bool,
    },
    Prefix(PrefixSubCmd),
    Wasm {
        path: PathBuf,
        func: Option<String>,
        args: Vec<i64>,
        fuel: u64,
        json: bool,
    },
    CompileWasm {
        path: PathBuf,
        out: Option<PathBuf>,
        json: bool,
    },
    Translate {
        path: PathBuf,
        to: LanguageKind,
        json: bool,
    },
    Drivers {
        api: Option<SourceDriverApi>,
        target_os: Option<TargetOs>,
        target_arch: Option<CpuArch>,
        json: bool,
    },
}

fn parse_kv(raw: &str) -> Result<(String, String), String> {
    let (k, v) = raw
        .split_once('=')
        .ok_or_else(|| format!("Use o formato CHAVE=VALOR (recebido: '{raw}')"))?;
    let key = k.trim();
    if key.is_empty() {
        return Err("Nome da variável não pode ser vazio.".to_string());
    }
    Ok((key.to_string(), v.to_string()))
}

fn parse_lang_target(raw: &str) -> Option<LanguageKind> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "rust" | "rs" => Some(LanguageKind::Rust),
        "python" | "py" => Some(LanguageKind::Python),
        "javascript" | "js" => Some(LanguageKind::JavaScript),
        _ => None,
    }
}

pub fn parse_cli(args: &[String]) -> Result<CliCmd, String> {
    if args.is_empty() {
        return Ok(CliCmd::Help);
    }

    match args[0].as_str() {
        "--help" | "-h" | "help" => Ok(CliCmd::Help),
        "--version" | "-v" | "-V" => Ok(CliCmd::Version),
        "--self-test" => Ok(CliCmd::SelfTest),
        "doctor" => {
            let mut json = false;
            for arg in &args[1..] {
                match arg.as_str() {
                    "--json" => json = true,
                    other => return Err(format!("Argumento desconhecido em doctor: '{other}'")),
                }
            }
            Ok(CliCmd::Doctor { json })
        }
        "inspect" => parse_inspect(&args[1..]),
        "plan" => parse_plan(&args[1..]),
        "run" => parse_run(&args[1..]),
        "prefix" => parse_prefix(&args[1..]).map(CliCmd::Prefix),
        "wasm" => parse_wasm(&args[1..]),
        "compile-wasm" => parse_compile_wasm(&args[1..]),
        "translate" => parse_translate(&args[1..]),
        "drivers" => parse_drivers(&args[1..]),
        other => Err(format!("Comando desconhecido: '{other}'. Use --help.")),
    }
}

fn parse_inspect(rest: &[String]) -> Result<CliCmd, String> {
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    for arg in rest {
        match arg.as_str() {
            "--json" => json = true,
            s if s.starts_with("--") => return Err(format!("Flag desconhecida em inspect: '{s}'")),
            s => {
                if path.is_some() {
                    return Err(format!("Caminho extra inesperado: '{s}'"));
                }
                path = Some(PathBuf::from(s));
            }
        }
    }
    let p = path.ok_or("Uso: riva-bridge inspect <arquivo> [--json]")?;
    Ok(CliCmd::Inspect { path: p, json })
}

fn parse_plan(rest: &[String]) -> Result<CliCmd, String> {
    let mut path: Option<PathBuf> = None;
    let mut json = false;
    let mut target_os: Option<TargetOs> = None;
    let mut target_arch: Option<CpuArch> = None;

    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--os" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o valor após --os.")?;
                target_os = Some(
                    TargetOs::from_id(val)
                        .ok_or_else(|| format!("SO inválido em --os: '{val}'"))?,
                );
            }
            "--arch" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o valor após --arch.")?;
                target_arch = Some(
                    CpuArch::from_id(val)
                        .ok_or_else(|| format!("Arquitetura inválida em --arch: '{val}'"))?,
                );
            }
            s if s.starts_with("--") => return Err(format!("Flag desconhecida em plan: '{s}'")),
            s => {
                if path.is_some() {
                    return Err(format!("Caminho extra inesperado: '{s}'"));
                }
                path = Some(PathBuf::from(s));
            }
        }
        i += 1;
    }
    let p = path.ok_or("Uso: riva-bridge plan <arquivo> [--os <so>] [--arch <cpu>] [--json]")?;
    Ok(CliCmd::Plan {
        path: p,
        target_os,
        target_arch,
        json,
    })
}

fn parse_run(rest: &[String]) -> Result<CliCmd, String> {
    let mut path: Option<PathBuf> = None;
    let mut prefix_id = "default".to_string();
    let mut profile = PrefixProfile::Universal;
    let mut timeout_secs: u64 = 30;
    let mut env = Vec::new();
    let mut base_dir: Option<PathBuf> = None;
    let mut pass_args = Vec::new();
    let mut json = false;

    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--" => {
                pass_args.extend(rest[i + 1..].iter().cloned());
                break;
            }
            "--json" => json = true,
            "--prefix" => {
                i += 1;
                prefix_id = rest
                    .get(i)
                    .ok_or("Faltou o nome do prefixo após --prefix.")?
                    .clone();
            }
            "--profile" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o perfil após --profile.")?;
                profile = PrefixProfile::from_id(val)
                    .ok_or_else(|| format!("Perfil inválido: '{val}'"))?;
            }
            "--timeout" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou os segundos após --timeout.")?;
                timeout_secs = val
                    .parse()
                    .map_err(|_| format!("Timeout inválido: '{val}'"))?;
            }
            "--env" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou CHAVE=VALOR após --env.")?;
                env.push(parse_kv(val)?);
            }
            "--base-dir" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o caminho após --base-dir.")?;
                base_dir = Some(PathBuf::from(val));
            }
            s if s.starts_with("--") => return Err(format!("Flag desconhecida em run: '{s}'")),
            s => {
                if path.is_some() {
                    return Err(format!("Caminho extra inesperado em run: '{s}'."));
                }
                path = Some(PathBuf::from(s));
            }
        }
        i += 1;
    }

    let p = path.ok_or("Uso: riva-bridge run <arquivo> [--prefix <id>] [--timeout <seg>] [--env K=V] [-- args...]")?;
    Ok(CliCmd::Run {
        path: p,
        prefix_id,
        profile,
        timeout_secs,
        env,
        base_dir,
        args: pass_args,
        json,
    })
}

fn parse_prefix(rest: &[String]) -> Result<PrefixSubCmd, String> {
    let sub = rest
        .first()
        .map(String::as_str)
        .ok_or("Uso: riva-bridge prefix <list|create|info|set-env|remove> ...")?;

    let mut base_dir: Option<PathBuf> = None;
    let mut json = false;
    let mut profile = PrefixProfile::Universal;
    let mut env = Vec::new();
    let mut positional = Vec::new();

    let mut i = 1;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--base-dir" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o caminho após --base-dir.")?;
                base_dir = Some(PathBuf::from(val));
            }
            "--profile" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o perfil após --profile.")?;
                profile = PrefixProfile::from_id(val)
                    .ok_or_else(|| format!("Perfil inválido: '{val}'"))?;
            }
            "--env" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou CHAVE=VALOR após --env.")?;
                env.push(parse_kv(val)?);
            }
            s if s.starts_with("--") => {
                return Err(format!("Flag desconhecida em prefix {sub}: '{s}'"));
            }
            s => positional.push(s.to_string()),
        }
        i += 1;
    }

    match sub {
        "list" => Ok(PrefixSubCmd::List { base_dir, json }),
        "create" => {
            let id = positional
                .first()
                .ok_or("Uso: riva-bridge prefix create <id> [--profile <...>]")?
                .clone();
            Ok(PrefixSubCmd::Create {
                id,
                profile,
                env,
                base_dir,
                json,
            })
        }
        "info" => {
            let id = positional
                .first()
                .ok_or("Uso: riva-bridge prefix info <id>")?
                .clone();
            Ok(PrefixSubCmd::Info { id, base_dir, json })
        }
        "set-env" => {
            if positional.len() < 2 {
                return Err("Uso: riva-bridge prefix set-env <id> CHAVE=VALOR".to_string());
            }
            let (key, value) = parse_kv(&positional[1])?;
            Ok(PrefixSubCmd::SetEnv {
                id: positional[0].clone(),
                key,
                value,
                base_dir,
                json,
            })
        }
        "remove" | "rm" => {
            let id = positional
                .first()
                .ok_or("Uso: riva-bridge prefix remove <id>")?
                .clone();
            Ok(PrefixSubCmd::Remove { id, base_dir })
        }
        other => Err(format!("Subcomando prefix desconhecido: '{other}'")),
    }
}

fn parse_wasm(rest: &[String]) -> Result<CliCmd, String> {
    let mut path: Option<PathBuf> = None;
    let mut func: Option<String> = None;
    let mut args = Vec::new();
    let mut fuel: u64 = 5_000_000;
    let mut json = false;

    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--func" => {
                i += 1;
                func = Some(
                    rest.get(i)
                        .ok_or("Faltou o nome da função após --func.")?
                        .clone(),
                );
            }
            "--arg" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o número inteiro após --arg.")?;
                let parsed: i64 = val
                    .parse()
                    .map_err(|_| format!("Argumento inteiro inválido em --arg: '{val}'"))?;
                args.push(parsed);
            }
            "--fuel" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o limite após --fuel.")?;
                fuel = val
                    .parse()
                    .map_err(|_| format!("Valor inválido em --fuel: '{val}'"))?;
            }
            s if s.starts_with("--") => return Err(format!("Flag desconhecida em wasm: '{s}'")),
            s => {
                if path.is_some() {
                    return Err(format!("Caminho extra inesperado em wasm: '{s}'"));
                }
                path = Some(PathBuf::from(s));
            }
        }
        i += 1;
    }

    let p = path.ok_or("Uso: riva-bridge wasm <arquivo.wasm> [--func <nome>] [--arg <int>]... [--fuel <N>]")?;
    Ok(CliCmd::Wasm {
        path: p,
        func,
        args,
        fuel,
        json,
    })
}

fn parse_compile_wasm(rest: &[String]) -> Result<CliCmd, String> {
    let mut path: Option<PathBuf> = None;
    let mut out: Option<PathBuf> = None;
    let mut json = false;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--out" | "-o" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o caminho após --out.")?;
                out = Some(PathBuf::from(val));
            }
            s if s.starts_with("--") => {
                return Err(format!("Flag desconhecida em compile-wasm: '{s}'"));
            }
            s => {
                if path.is_some() {
                    return Err(format!("Caminho extra inesperado: '{s}'"));
                }
                path = Some(PathBuf::from(s));
            }
        }
        i += 1;
    }
    let p = path.ok_or("Uso: riva-bridge compile-wasm <arquivo.rs> [--out <saida.wasm>]")?;
    Ok(CliCmd::CompileWasm { path: p, out, json })
}

fn parse_translate(rest: &[String]) -> Result<CliCmd, String> {
    let mut path: Option<PathBuf> = None;
    let mut to: Option<LanguageKind> = None;
    let mut json = false;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--to" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou a linguagem após --to.")?;
                to = Some(
                    parse_lang_target(val)
                        .ok_or_else(|| format!("Alvo inválido em --to: '{val}' (use rust, python ou javascript)"))?,
                );
            }
            s if s.starts_with("--") => {
                return Err(format!("Flag desconhecida em translate: '{s}'"));
            }
            s => {
                if path.is_some() {
                    return Err(format!("Caminho extra inesperado: '{s}'"));
                }
                path = Some(PathBuf::from(s));
            }
        }
        i += 1;
    }
    let p = path.ok_or("Uso: riva-bridge translate <arquivo> --to <rust|python|javascript>")?;
    let target = to.ok_or("Faltou `--to <rust|python|javascript>`.")?;
    Ok(CliCmd::Translate {
        path: p,
        to: target,
        json,
    })
}

fn parse_drivers(rest: &[String]) -> Result<CliCmd, String> {
    let mut api: Option<SourceDriverApi> = None;
    let mut target_os: Option<TargetOs> = None;
    let mut target_arch: Option<CpuArch> = None;
    let mut json = false;
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--json" => json = true,
            "--api" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou a API após --api.")?;
                api = Some(
                    SourceDriverApi::from_id(val)
                        .ok_or_else(|| format!("API desconhecida em --api: '{val}'"))?,
                );
            }
            "--os" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou o SO após --os.")?;
                target_os = Some(
                    TargetOs::from_id(val)
                        .ok_or_else(|| format!("SO inválido em --os: '{val}'"))?,
                );
            }
            "--arch" => {
                i += 1;
                let val = rest.get(i).ok_or("Faltou a CPU após --arch.")?;
                target_arch = Some(
                    CpuArch::from_id(val)
                        .ok_or_else(|| format!("CPU inválida em --arch: '{val}'"))?,
                );
            }
            other => return Err(format!("Argumento desconhecido em drivers: '{other}'")),
        }
        i += 1;
    }
    Ok(CliCmd::Drivers {
        api,
        target_os,
        target_arch,
        json,
    })
}

fn print_help() {
    println!(
        "RivaBridge v{BRIDGE_VERSION} — Orquestrador OmniBridge & OmniDrivers
Uso:
  riva-bridge inspect <arquivo> [--json]                  Inspeciona PE/ELF/Mach-O/WASM/APK/JAR/scripts
  riva-bridge doctor [--json]                             Detecta SO, CPU e runtimes/tradutores do host
  riva-bridge plan <arquivo> [--os <so>] [--arch <cpu>] [--json]
  riva-bridge run <arquivo> [--prefix <id>] [--profile <...>] [--timeout <s >] [--env K=V] [-- args...]
  riva-bridge prefix <list|create|info|set-env|remove> ...
  riva-bridge wasm <arquivo.wasm> [--func <nome>] [--arg <int>]... [--fuel <N>] [--json]
  riva-bridge compile-wasm <arquivo.rs> [--out <saida.wasm>] [--json]
  riva-bridge translate <arquivo> --to <rust|python|javascript> [--json]
  riva-bridge drivers [--api <d3d11|d3d12|opengl|vulkan|webgpu|virtio|wasapi|xinput>] [--os <so>] [--arch <cpu>]
  riva-bridge --self-test | --version | --help"
    );
}

fn print_artifact(info: &ArtifactInfo) {
    println!("Artefato   : {}", info.name);
    println!("Formato    : {}", info.format.label());
    println!("SO Alvo    : {}", info.target_os.label());
    println!("CPU        : {}", info.arch.label());
    if !info.extra_arches.is_empty() {
        let extras: Vec<&str> = info.extra_arches.iter().map(|a| a.label()).collect();
        println!("Fat Slices : {}", extras.join(", "));
    }
    println!("Linguagem  : {}", info.language.label());
    println!("Subsistema : {}", info.subsystem.label());
    if let Some(b64) = info.is_64bit {
        println!("Largura    : {}", if b64 { "64-bit" } else { "32-bit" });
    }
    for d in &info.details {
        println!("Detalhe    : {d}");
    }
}

fn print_doctor(env: &HostEnvironment) {
    println!("Host OS    : {}", env.os.label());
    println!("Host CPU   : {}", env.arch.label());
    println!("Runtimes / Tradutores:");
    for rt in &env.runtimes {
        let mark = if rt.available { "[OK]    " } else { "[AUSENT]" };
        let path_info = rt.path.as_deref().unwrap_or("-");
        println!("  {mark} {:<24} ({:<10}) {}", rt.name, rt.category, path_info);
    }
}

fn print_plan(plan: &CompatibilityPlan) {
    print_artifact(&plan.artifact);
    println!("---");
    println!(
        "Destino    : {} ({})",
        plan.host_os.label(),
        plan.host_arch.label()
    );
    println!("Estratégia : {}", plan.strategy.label());
    println!("Viável?    : {}", if plan.feasible { "Sim" } else { "Requer backend" });
    if !plan.translation_layers.is_empty() {
        println!("Camadas    : {}", plan.translation_layers.join(" -> "));
    }
    if let Some(ref cmd) = plan.command_preview {
        println!("Comando    : {cmd}");
    }
    for (k, v) in &plan.required_env {
        println!("Env        : {k}={v}");
    }
    if !plan.missing_backends.is_empty() {
        println!("Faltando   : {}", plan.missing_backends.join(", "));
    }
    for note in &plan.notes {
        println!("Nota       : {note}");
    }
}

fn print_execution(res: &ExecutionResult) {
    println!("Prefixo    : {} ({})", res.launch.prefix_id, res.launch.prefix_root);
    println!("Estratégia : {}", res.launch.strategy.label());
    for (idx, step) in res.launch.steps.iter().enumerate() {
        println!(
            "Passo {}    : {} {}  [{}]",
            idx + 1,
            step.program,
            step.args.join(" "),
            step.description
        );
    }
    println!(
        "Resultado  : {} · Código={:?} · Timeout={} · Tempo={} ms",
        if res.success { "SUCESSO" } else { "FALHA" },
        res.exit_code,
        res.timed_out,
        res.duration_ms
    );
    if !res.stdout.trim().is_empty() {
        println!("--- STDOUT ---\n{}", res.stdout.trim_end());
    }
    if !res.stderr.trim().is_empty() {
        println!("--- STDERR ---\n{}", res.stderr.trim_end());
    }
}

fn print_prefix_info(cfg: &PrefixConfig, root: &std::path::Path, mgr: &PrefixManager) {
    println!("Prefixo    : {}", cfg.id);
    println!("Perfil     : {}", cfg.profile.label());
    println!("Diretório  : {}", root.display());
    println!("DXVK       : {}", if cfg.dxvk_enabled { "ativado" } else { "desativado" });
    if cfg.env.is_empty() {
        println!("Variáveis  : (nenhuma)");
    } else {
        println!("Variáveis  :");
        for (k, v) in &cfg.env {
            println!("  {k}={v}");
        }
    }
    let logs = mgr.read_run_logs(&cfg.id);
    println!("Histórico  : {} execução(ões)", logs.len());
    for log in logs.iter().rev().take(5) {
        println!(
            "  • {} · {:?} · exit={:?} · {} ms",
            log.artifact, log.strategy, log.exit_code, log.duration_ms
        );
    }
}

fn print_driver_plans(plans: &[DriverStackPlan]) {
    for p in plans {
        println!(
            "[{}] {} -> {} ({})",
            p.domain.label(),
            p.source_api.label(),
            p.host_os.label(),
            p.host_arch.label()
        );
        println!("  Cadeia : {}", p.translation_chain.join(" -> "));
        if !p.reference_projects.is_empty() {
            println!("  Refs   : {}", p.reference_projects.join(", "));
        }
        for n in &p.notes {
            println!("  Nota   : {n}");
        }
    }
}

fn build_target_env(target_os: Option<TargetOs>, target_arch: Option<CpuArch>) -> HostEnvironment {
    let real = detect_host_environment();
    match (target_os, target_arch) {
        (None, None) => real,
        (os_opt, arch_opt) => {
            let os = os_opt.unwrap_or(real.os);
            let arch = arch_opt.unwrap_or(real.arch);
            if os == real.os && arch == real.arch {
                return real;
            }
            let defaults: &[RuntimeKind] = match (os, arch) {
                (TargetOs::Linux, CpuArch::Aarch64 | CpuArch::Riscv64) => &[
                    RuntimeKind::Wine,
                    RuntimeKind::Box64,
                    RuntimeKind::QemuX86_64,
                    RuntimeKind::Wasmtime,
                    RuntimeKind::Python,
                ],
                (TargetOs::Linux, CpuArch::X86_64) => &[
                    RuntimeKind::Proton,
                    RuntimeKind::Wine,
                    RuntimeKind::QemuAarch64,
                    RuntimeKind::QemuRiscv64,
                    RuntimeKind::Wasmtime,
                    RuntimeKind::Python,
                ],
                (TargetOs::Windows, _) => &[
                    RuntimeKind::Wsl2,
                    RuntimeKind::Python,
                    RuntimeKind::Node,
                    RuntimeKind::Java,
                    RuntimeKind::Dotnet,
                    RuntimeKind::Rustc,
                ],
                (TargetOs::MacOs, _) => &[
                    RuntimeKind::Wine,
                    RuntimeKind::Wasmtime,
                    RuntimeKind::Python,
                    RuntimeKind::Node,
                ],
                _ => &[RuntimeKind::Wasmtime, RuntimeKind::Python],
            };
            simulated_host(os, arch, defaults)
        }
    }
}

fn run_self_test() -> Result<(), String> {
    let host = detect_host_environment();
    if host.os == TargetOs::Unknown {
        return Err("TargetOs::current() retornou Unknown".to_string());
    }
    let wasm = inspect_bytes("app.wasm", b"\x00asm\x0d\x00\x01\x00");
    let sim = simulated_host(TargetOs::Linux, CpuArch::Riscv64, &[RuntimeKind::Wasmtime]);
    let plan = plan_execution(&wasm, &sim);
    if !plan.feasible {
        return Err("Falha ao planejar WASI em RISC-V 64".to_string());
    }

    let d3d = plan_driver_stack(SourceDriverApi::Direct3D11, TargetOs::Linux, CpuArch::Aarch64);
    if d3d.translation_chain.is_empty() {
        return Err("Falha no OmniDrivers para D3D11/Linux/ARM64".to_string());
    }

    let base = std::env::temp_dir().join("rivabridge_selftest_v03");
    if base.exists() {
        let _ = fs::remove_dir_all(&base);
    }
    fs::create_dir_all(&base).map_err(|e| format!("Falha temp_dir: {e}"))?;
    let mgr = PrefixManager::new(base.clone());

    let py = base.join("hello.py");
    fs::write(&py, "print('BRIDGE_PY_OK')\n").map_err(|e| e.to_string())?;
    let r_py = execute_artifact(
        &py,
        &mgr,
        &RunOptions {
            prefix_id: "selftest".to_string(),
            ..Default::default()
        },
    )?;
    if !r_py.success || !r_py.stdout.contains("BRIDGE_PY_OK") {
        return Err(format!("Falha Python self-test: {}", r_py.stderr));
    }

    let js = base.join("hello.js");
    fs::write(&js, "console.log('BRIDGE_JS_OK');\n").map_err(|e| e.to_string())?;
    let r_js = execute_artifact(
        &js,
        &mgr,
        &RunOptions {
            prefix_id: "selftest".to_string(),
            ..Default::default()
        },
    )?;
    if !r_js.success || !r_js.stdout.contains("BRIDGE_JS_OK") {
        return Err(format!("Falha Node self-test: {}", r_js.stderr));
    }

    let rs = base.join("hello.rs");
    fs::write(&rs, "fn main() { println!(\"BRIDGE_RS_OK\"); }\n").map_err(|e| e.to_string())?;
    let r_rs = execute_artifact(
        &rs,
        &mgr,
        &RunOptions {
            prefix_id: "selftest".to_string(),
            ..Default::default()
        },
    )?;
    if !r_rs.success || !r_rs.stdout.contains("BRIDGE_RS_OK") {
        return Err(format!("Falha Rust self-test: {}", r_rs.stderr));
    }

    // Compila Rust -> WASM e executa no motor embutido wasmi
    let rs_wasm = base.join("calc_wasm.rs");
    let wasm_out = base.join("calc_wasm.wasm");
    fs::write(
        &rs_wasm,
        "#[no_mangle]\npub extern \"C\" fn multi(a: i32, b: i32) -> i32 { a * b }\n",
    )
    .map_err(|e| e.to_string())?;
    compile_rust_to_wasm(&rs_wasm, &wasm_out)?;
    let w_res = run_wasm_file(
        &wasm_out,
        &WasmRunOptions {
            func_name: Some("multi".to_string()),
            int_args: vec![6, 7],
            ..Default::default()
        },
    )?;
    if w_res.return_values != vec!["42".to_string()] {
        return Err(format!("Retorno WASM inesperado: {:?}", w_res.return_values));
    }

    let _ = fs::remove_dir_all(&base);
    println!("RIVABRIDGE_SELFTEST_OK");
    Ok(())
}

fn make_manager(base_dir: Option<PathBuf>) -> PrefixManager {
    match base_dir {
        Some(dir) => PrefixManager::new(dir),
        None => PrefixManager::new_default(),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = match parse_cli(&args) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Erro: {err}");
            std::process::exit(1);
        }
    };

    match cmd {
        CliCmd::Help => print_help(),
        CliCmd::Version => println!("RivaBridge {BRIDGE_VERSION}"),
        CliCmd::SelfTest => {
            if let Err(err) = run_self_test() {
                eprintln!("RIVABRIDGE_SELFTEST_FAIL: {err}");
                std::process::exit(1);
            }
        }
        CliCmd::Doctor { json } => {
            let env = detect_host_environment();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&env).unwrap_or_else(|_| "{}".to_string())
                );
            } else {
                print_doctor(&env);
            }
        }
        CliCmd::Inspect { path, json } => match inspect_file(&path) {
            Ok(info) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&info).unwrap_or_else(|_| "{}".to_string())
                    );
                } else {
                    print_artifact(&info);
                }
            }
            Err(err) => {
                eprintln!("Erro: {err}");
                std::process::exit(1);
            }
        },
        CliCmd::Plan {
            path,
            target_os,
            target_arch,
            json,
        } => match inspect_file(&path) {
            Ok(info) => {
                let env = build_target_env(target_os, target_arch);
                let plan = plan_execution(&info, &env);
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&plan).unwrap_or_else(|_| "{}".to_string())
                    );
                } else {
                    print_plan(&plan);
                }
            }
            Err(err) => {
                eprintln!("Erro: {err}");
                std::process::exit(1);
            }
        },
        CliCmd::Run {
            path,
            prefix_id,
            profile,
            timeout_secs,
            env,
            base_dir,
            args: pass_args,
            json,
        } => {
            let mgr = make_manager(base_dir);
            let opts = RunOptions {
                prefix_id,
                args: pass_args,
                extra_env: env,
                timeout_secs,
                working_dir: None,
                profile,
            };
            match execute_artifact(&path, &mgr, &opts) {
                Ok(res) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        print_execution(&res);
                    }
                    if !res.success {
                        std::process::exit(res.exit_code.unwrap_or(1));
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        CliCmd::Prefix(sub) => handle_prefix(sub),
        CliCmd::Wasm {
            path,
            func,
            args: int_args,
            fuel,
            json,
        } => match run_wasm_file(
            &path,
            &WasmRunOptions {
                func_name: func,
                int_args,
                wasi_args: vec![path.display().to_string()],
                wasi_env: Vec::new(),
                fuel_limit: fuel,
            },
        ) {
            Ok(res) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".to_string())
                    );
                } else {
                    println!("Entrypoint : {}", res.entrypoint);
                    println!("Exit Code  : {}", res.exit_code);
                    println!("Fuel usado : {}", res.fuel_consumed);
                    println!("Exports    : {}", res.exports.join(", "));
                    if !res.return_values.is_empty() {
                        println!("Retorno    : {}", res.return_values.join(", "));
                    }
                    if !res.stdout.is_empty() {
                        println!("--- STDOUT ---\n{}", res.stdout.trim_end());
                    }
                    if !res.stderr.is_empty() {
                        println!("--- STDERR ---\n{}", res.stderr.trim_end());
                    }
                }
                if res.exit_code != 0 {
                    std::process::exit(res.exit_code);
                }
            }
            Err(err) => {
                eprintln!("Erro WASM: {err}");
                std::process::exit(1);
            }
        },
        CliCmd::CompileWasm { path, out, json } => {
            let target_out = out.unwrap_or_else(|| path.with_extension("wasm"));
            match compile_rust_to_wasm(&path, &target_out) {
                Ok(res) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        println!("Compilado  : {} -> {} ({} B)", res.source, res.output_wasm, res.size_bytes);
                        println!("Comando    : {}", res.command);
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        CliCmd::Translate { path, to, json } => {
            let info = match inspect_file(&path) {
                Ok(i) => i,
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            };
            let source = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("Erro ao ler '{}': {err}", path.display());
                    std::process::exit(1);
                }
            };
            match translate_source(&source, info.language, to) {
                Ok(rep) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&rep).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        println!("// Traduzido {} -> {} ({} linha(s))", rep.from.label(), rep.to.label(), rep.converted_lines);
                        for w in &rep.warnings {
                            println!("// AVISO: {w}");
                        }
                        println!("{}", rep.translated_code);
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        CliCmd::Drivers {
            api,
            target_os,
            target_arch,
            json,
        } => {
            let os = target_os.unwrap_or_else(TargetOs::current);
            let arch = target_arch.unwrap_or_else(CpuArch::current);
            let plans = match api {
                Some(a) => vec![plan_driver_stack(a, os, arch)],
                None => list_reference_stacks(os, arch),
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&plans).unwrap_or_else(|_| "[]".to_string())
                );
            } else {
                print_driver_plans(&plans);
            }
        }
    }
}

fn handle_prefix(sub: PrefixSubCmd) {
    match sub {
        PrefixSubCmd::List { base_dir, json } => {
            let mgr = make_manager(base_dir);
            match mgr.list() {
                Ok(items) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&items).unwrap_or_else(|_| "[]".to_string())
                        );
                    } else if items.is_empty() {
                        println!("Nenhum prefixo criado em {}", mgr.prefixes_dir().display());
                    } else {
                        for item in items {
                            println!(
                                "• {:<18} [{}] · env={} · execs={} · {}",
                                item.id,
                                item.profile.label(),
                                item.env_count,
                                item.runs_count,
                                item.root
                            );
                        }
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        PrefixSubCmd::Create {
            id,
            profile,
            env,
            base_dir,
            json,
        } => {
            let mgr = make_manager(base_dir);
            match mgr.create_or_load(&id, profile) {
                Ok((mut cfg, root)) => {
                    for (k, v) in env {
                        cfg.env.insert(k, v);
                    }
                    if let Err(err) = mgr.save(&cfg) {
                        eprintln!("Erro: {err}");
                        std::process::exit(1);
                    }
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        print_prefix_info(&cfg, &root, &mgr);
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        PrefixSubCmd::Info { id, base_dir, json } => {
            let mgr = make_manager(base_dir);
            match mgr.load(&id) {
                Ok((cfg, root)) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        print_prefix_info(&cfg, &root, &mgr);
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        PrefixSubCmd::SetEnv {
            id,
            key,
            value,
            base_dir,
            json,
        } => {
            let mgr = make_manager(base_dir);
            match mgr.set_env(&id, &key, &value) {
                Ok(cfg) => {
                    if json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&cfg).unwrap_or_else(|_| "{}".to_string())
                        );
                    } else {
                        println!("Variável {key} gravada no prefixo '{}'.", cfg.id);
                    }
                }
                Err(err) => {
                    eprintln!("Erro: {err}");
                    std::process::exit(1);
                }
            }
        }
        PrefixSubCmd::Remove { id, base_dir } => {
            let mgr = make_manager(base_dir);
            if let Err(err) = mgr.delete(&id) {
                eprintln!("Erro: {err}");
                std::process::exit(1);
            }
            println!("Prefixo '{id}' removido.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_subcomandos_cli() {
        let a = ["doctor", "--json"]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        assert_eq!(parse_cli(&a).unwrap(), CliCmd::Doctor { json: true });

        let w = ["wasm", "mod.wasm", "--func", "soma", "--arg", "10", "--arg", "32"]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            parse_cli(&w).unwrap(),
            CliCmd::Wasm {
                path: PathBuf::from("mod.wasm"),
                func: Some("soma".to_string()),
                args: vec![10, 32],
                fuel: 5_000_000,
                json: false,
            }
        );

        let d = ["drivers", "--api", "d3d12", "--os", "linux", "--arch", "aarch64"]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        assert_eq!(
            parse_cli(&d).unwrap(),
            CliCmd::Drivers {
                api: Some(SourceDriverApi::Direct3D12),
                target_os: Some(TargetOs::Linux),
                target_arch: Some(CpuArch::Aarch64),
                json: false,
            }
        );
    }
}
