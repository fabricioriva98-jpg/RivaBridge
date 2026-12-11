use crate::prefix::now_unix_secs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use wasmi::core::ValType;
use wasmi::{Caller, Config, Engine, Error, Extern, Linker, Module, Store, Val};

const WASI_ESUCCESS: i32 = 0;
const WASI_EBADF: i32 = 8;
const WASI_EFAULT: i32 = 21;
const WASI_EINVAL: i32 = 28;
const MAX_CAPTURE_BYTES: usize = 512 * 1024;

/// Opções para executar um módulo WebAssembly/WASI no motor embutido `wasmi`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmRunOptions {
    pub func_name: Option<String>,
    pub int_args: Vec<i64>,
    pub wasi_args: Vec<String>,
    pub wasi_env: Vec<(String, String)>,
    pub fuel_limit: u64,
}

impl Default for WasmRunOptions {
    fn default() -> Self {
        Self {
            func_name: None,
            int_args: Vec::new(),
            wasi_args: Vec::new(),
            wasi_env: Vec::new(),
            fuel_limit: 5_000_000,
        }
    }
}

/// Resultado da execução de um módulo WebAssembly em memória.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmRunResult {
    pub entrypoint: String,
    pub exit_code: i32,
    pub return_values: Vec<String>,
    pub stdout: String,
    pub stderr: String,
    pub fuel_consumed: u64,
    pub exports: Vec<String>,
}

struct WasiState {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    args: Vec<Vec<u8>>,
    envs: Vec<Vec<u8>>,
    exit_code: Option<i32>,
    rng_state: u64,
}

impl WasiState {
    fn from_opts(opts: &WasmRunOptions) -> Self {
        let mut args = Vec::new();
        if opts.wasi_args.is_empty() {
            args.push(b"riva-bridge.wasm\0".to_vec());
        } else {
            for a in &opts.wasi_args {
                let mut v = a.as_bytes().to_vec();
                v.push(0);
                args.push(v);
            }
        }
        let mut envs = Vec::new();
        for (k, v) in &opts.wasi_env {
            let mut item = format!("{k}={v}").into_bytes();
            item.push(0);
            envs.push(item);
        }
        let seed = now_unix_secs() ^ 0x9E37_79B9_7F4A_7C15;
        Self {
            stdout: Vec::new(),
            stderr: Vec::new(),
            args,
            envs,
            exit_code: None,
            rng_state: if seed == 0 { 0xCAFE_BABE_1234 } else { seed },
        }
    }

    fn next_random_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }
}

fn read_u32_mem(mem: &wasmi::Memory, caller: &Caller<'_, WasiState>, addr: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    mem.read(caller, addr, &mut b).ok()?;
    Some(u32::from_le_bytes(b))
}

fn write_u32_mem(
    mem: &wasmi::Memory,
    caller: &mut Caller<'_, WasiState>,
    addr: usize,
    val: u32,
) -> bool {
    mem.write(caller, addr, &val.to_le_bytes()).is_ok()
}

fn write_string_array(
    caller: &mut Caller<'_, WasiState>,
    ptrs_addr: usize,
    buf_addr: usize,
    items: &[Vec<u8>],
) -> i32 {
    let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
        return WASI_EFAULT;
    };
    let mut cursor = buf_addr;
    for (idx, item) in items.iter().enumerate() {
        if !write_u32_mem(&mem, caller, ptrs_addr + idx * 4, cursor as u32) {
            return WASI_EFAULT;
        }
        if mem.write(&mut *caller, cursor, item).is_err() {
            return WASI_EFAULT;
        }
        cursor = cursor.saturating_add(item.len());
    }
    WASI_ESUCCESS
}

fn register_wasi_preview1(linker: &mut Linker<WasiState>) -> Result<(), String> {
    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "fd_write",
            |mut caller: Caller<'_, WasiState>,
             fd: i32,
             iovs_ptr: i32,
             iovs_len: i32,
             nwritten_ptr: i32|
             -> i32 {
                if fd != 1 && fd != 2 {
                    return WASI_EBADF;
                }
                let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
                    return WASI_EFAULT;
                };
                if iovs_ptr < 0 || iovs_len < 0 || nwritten_ptr < 0 {
                    return WASI_EINVAL;
                }

                let mut total_written: u32 = 0;
                for idx in 0..(iovs_len as usize).min(256) {
                    let base = (iovs_ptr as usize).saturating_add(idx * 8);
                    let Some(ptr) = read_u32_mem(&mem, &caller, base) else {
                        return WASI_EFAULT;
                    };
                    let Some(len) = read_u32_mem(&mem, &caller, base + 4) else {
                        return WASI_EFAULT;
                    };
                    let capped_len = (len as usize).min(MAX_CAPTURE_BYTES);
                    let mut chunk = vec![0u8; capped_len];
                    if mem.read(&caller, ptr as usize, &mut chunk).is_err() {
                        return WASI_EFAULT;
                    }
                    let target = if fd == 1 {
                        &mut caller.data_mut().stdout
                    } else {
                        &mut caller.data_mut().stderr
                    };
                    let avail = MAX_CAPTURE_BYTES.saturating_sub(target.len());
                    let take = chunk.len().min(avail);
                    target.extend_from_slice(&chunk[..take]);
                    total_written = total_written.saturating_add(len);
                }

                if !write_u32_mem(&mem, &mut caller, nwritten_ptr as usize, total_written) {
                    return WASI_EFAULT;
                }
                WASI_ESUCCESS
            },
        )
        .map_err(|e| format!("Falha linker fd_write: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "proc_exit",
            |mut caller: Caller<'_, WasiState>, code: i32| -> Result<(), Error> {
                caller.data_mut().exit_code = Some(code);
                Err(Error::i32_exit(code))
            },
        )
        .map_err(|e| format!("Falha linker proc_exit: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "args_sizes_get",
            |mut caller: Caller<'_, WasiState>, argc_ptr: i32, argv_buf_size_ptr: i32| -> i32 {
                let argc = caller.data().args.len() as u32;
                let buf_sz: u32 = caller
                    .data()
                    .args
                    .iter()
                    .map(|a| a.len() as u32)
                    .sum();
                let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
                    return WASI_EFAULT;
                };
                if !write_u32_mem(&mem, &mut caller, argc_ptr as usize, argc)
                    || !write_u32_mem(&mem, &mut caller, argv_buf_size_ptr as usize, buf_sz)
                {
                    return WASI_EFAULT;
                }
                WASI_ESUCCESS
            },
        )
        .map_err(|e| format!("Falha linker args_sizes_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "args_get",
            |mut caller: Caller<'_, WasiState>, argv_ptr: i32, argv_buf_ptr: i32| -> i32 {
                let items = caller.data().args.clone();
                write_string_array(&mut caller, argv_ptr as usize, argv_buf_ptr as usize, &items)
            },
        )
        .map_err(|e| format!("Falha linker args_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "environ_sizes_get",
            |mut caller: Caller<'_, WasiState>, envc_ptr: i32, env_buf_size_ptr: i32| -> i32 {
                let envc = caller.data().envs.len() as u32;
                let buf_sz: u32 = caller
                    .data()
                    .envs
                    .iter()
                    .map(|e| e.len() as u32)
                    .sum();
                let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
                    return WASI_EFAULT;
                };
                if !write_u32_mem(&mem, &mut caller, envc_ptr as usize, envc)
                    || !write_u32_mem(&mem, &mut caller, env_buf_size_ptr as usize, buf_sz)
                {
                    return WASI_EFAULT;
                }
                WASI_ESUCCESS
            },
        )
        .map_err(|e| format!("Falha linker environ_sizes_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "environ_get",
            |mut caller: Caller<'_, WasiState>, env_ptr: i32, env_buf_ptr: i32| -> i32 {
                let items = caller.data().envs.clone();
                write_string_array(&mut caller, env_ptr as usize, env_buf_ptr as usize, &items)
            },
        )
        .map_err(|e| format!("Falha linker environ_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "clock_time_get",
            |mut caller: Caller<'_, WasiState>, _id: i32, _precision: i64, time_ptr: i32| -> i32 {
                let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
                    return WASI_EFAULT;
                };
                let ns = now_unix_secs().saturating_mul(1_000_000_000);
                if mem.write(&mut caller, time_ptr as usize, &ns.to_le_bytes()).is_err() {
                    return WASI_EFAULT;
                }
                WASI_ESUCCESS
            },
        )
        .map_err(|e| format!("Falha linker clock_time_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "random_get",
            |mut caller: Caller<'_, WasiState>, buf_ptr: i32, buf_len: i32| -> i32 {
                if buf_ptr < 0 || buf_len < 0 {
                    return WASI_EINVAL;
                }
                let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
                    return WASI_EFAULT;
                };
                let len = (buf_len as usize).min(65_536);
                let mut out = Vec::with_capacity(len);
                while out.len() < len {
                    let v = caller.data_mut().next_random_u64().to_le_bytes();
                    let need = (len - out.len()).min(8);
                    out.extend_from_slice(&v[..need]);
                }
                if mem.write(&mut caller, buf_ptr as usize, &out).is_err() {
                    return WASI_EFAULT;
                }
                WASI_ESUCCESS
            },
        )
        .map_err(|e| format!("Falha linker random_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "fd_close",
            |_caller: Caller<'_, WasiState>, _fd: i32| -> i32 { WASI_ESUCCESS },
        )
        .map_err(|e| format!("Falha linker fd_close: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "fd_prestat_get",
            |_caller: Caller<'_, WasiState>, _fd: i32, _buf_ptr: i32| -> i32 { WASI_EBADF },
        )
        .map_err(|e| format!("Falha linker fd_prestat_get: {e}"))?;

    linker
        .func_wrap(
            "wasi_snapshot_preview1",
            "fd_fdstat_get",
            |mut caller: Caller<'_, WasiState>, _fd: i32, stat_ptr: i32| -> i32 {
                let Some(Extern::Memory(mem)) = caller.get_export("memory") else {
                    return WASI_EFAULT;
                };
                let zeros = [0u8; 24];
                if mem.write(&mut caller, stat_ptr as usize, &zeros).is_err() {
                    return WASI_EFAULT;
                }
                WASI_ESUCCESS
            },
        )
        .map_err(|e| format!("Falha linker fd_fdstat_get: {e}"))?;

    Ok(())
}

/// Executa um arquivo `.wasm` em memória no motor embutido `wasmi`.
pub fn run_wasm_file(path: &Path, opts: &WasmRunOptions) -> Result<WasmRunResult, String> {
    let bytes =
        fs::read(path).map_err(|e| format!("Falha ao ler '{}': {e}", path.display()))?;
    run_wasm_bytes(&bytes, opts)
}

/// Executa bytes `.wasm` (Core + WASI preview1) com controle de combustível e captura de stdio.
pub fn run_wasm_bytes(bytes: &[u8], opts: &WasmRunOptions) -> Result<WasmRunResult, String> {
    if bytes.starts_with(b"\x00asm")
        && bytes.len() >= 8
        && bytes[4..8] == [0x0D, 0x00, 0x01, 0x00]
    {
        return Err(
            "Este binário usa WASM Component Model (preview2); o runtime embutido `wasmi` executa módulos Core/WASI preview1 — use `wasmtime` no host."
                .to_string(),
        );
    }

    let mut cfg = Config::default();
    cfg.consume_fuel(true);
    let engine = Engine::new(&cfg);
    let module = Module::new(&engine, bytes)
        .map_err(|e| format!("Módulo WebAssembly inválido: {e}"))?;

    let mut store = Store::new(&engine, WasiState::from_opts(opts));
    let fuel_limit = opts.fuel_limit.max(1);
    store
        .set_fuel(fuel_limit)
        .map_err(|e| format!("Falha ao configurar fuel WASM: {e}"))?;

    let mut linker = Linker::new(&engine);
    register_wasi_preview1(&mut linker)?;

    let instance = linker
        .instantiate(&mut store, &module)
        .map_err(|e| format!("Falha ao instanciar módulo WASM (imports ausentes?): {e}"))?
        .start(&mut store)
        .map_err(|e| format!("Falha na função `start` do WASM: {e}"))?;

    let mut exports = Vec::new();
    let mut func_exports = Vec::new();
    for exp in instance.exports(&store) {
        let name = exp.name().to_string();
        if matches!(exp.into_extern(), Extern::Func(_)) {
            func_exports.push(name.clone());
        }
        exports.push(name);
    }

    let entrypoint = if let Some(ref f) = opts.func_name {
        f.clone()
    } else if func_exports.iter().any(|n| n == "_start") {
        "_start".to_string()
    } else if func_exports.iter().any(|n| n == "main") {
        "main".to_string()
    } else if func_exports.len() == 1 {
        func_exports[0].clone()
    } else if let Some(first) = func_exports.first() {
        first.clone()
    } else {
        return Err("O módulo WebAssembly não exporta nenhuma função executável.".to_string());
    };

    let func = instance
        .get_func(&store, &entrypoint)
        .ok_or_else(|| {
            format!(
                "Função '{}' não encontrada nos exports ({:?}).",
                entrypoint, func_exports
            )
        })?;

    let func_ty = func.ty(&store);
    let param_tys = func_ty.params();
    if opts.int_args.len() < param_tys.len() {
        return Err(format!(
            "A função '{}' espera {} argumento(s), mas {} foram fornecidos.",
            entrypoint,
            param_tys.len(),
            opts.int_args.len()
        ));
    }

    let mut call_params = Vec::with_capacity(param_tys.len());
    for (idx, pty) in param_tys.iter().enumerate() {
        let raw = opts.int_args[idx];
        let val = match pty {
            ValType::I32 => Val::I32(raw as i32),
            ValType::I64 => Val::I64(raw),
            ValType::F32 => Val::F32((raw as f32).into()),
            ValType::F64 => Val::F64((raw as f64).into()),
            other => {
                return Err(format!(
                    "Tipo de parâmetro não suportado via CLI para '{}': {other:?}",
                    entrypoint
                ));
            }
        };
        call_params.push(val);
    }

    let mut raw_results = vec![Val::I32(0); func_ty.results().len()];
    let call_outcome = func.call(&mut store, &call_params, &mut raw_results);

    let remaining_fuel = store.get_fuel().unwrap_or(0);
    let fuel_consumed = fuel_limit.saturating_sub(remaining_fuel);

    let mut exit_code = 0i32;
    if let Err(err) = call_outcome {
        if let Some(code) = store.data().exit_code {
            exit_code = code;
        } else if remaining_fuel == 0 {
            return Err(format!(
                "Limite de fuel WebAssembly excedido ({fuel_limit} instruções) — execução interrompida."
            ));
        } else {
            return Err(format!("Erro em tempo de execução WASM ({entrypoint}): {err}"));
        }
    }

    let return_values = raw_results.iter().map(format_wasm_val).collect();
    let stdout = String::from_utf8_lossy(&store.data().stdout).into_owned();
    let stderr = String::from_utf8_lossy(&store.data().stderr).into_owned();

    Ok(WasmRunResult {
        entrypoint,
        exit_code,
        return_values,
        stdout,
        stderr,
        fuel_consumed,
        exports,
    })
}

fn format_wasm_val(val: &Val) -> String {
    match val {
        Val::I32(v) => v.to_string(),
        Val::I64(v) => v.to_string(),
        Val::F32(v) => v.to_float().to_string(),
        Val::F64(v) => v.to_float().to_string(),
        other => format!("{other:?}"),
    }
}
