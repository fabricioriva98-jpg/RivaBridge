pub mod doctor;
pub mod drivers;
pub mod inspect;
pub mod model;
pub mod planner;
pub mod polyglot;
pub mod prefix;
pub mod runner;
pub mod wasm_runtime;

pub const BRIDGE_VERSION: &str = "0.3.0";

#[cfg(test)]
mod tests {
    use crate::doctor::simulated_host;
    use crate::drivers::{list_reference_stacks, plan_driver_stack, DriverDomain, SourceDriverApi};
    use crate::inspect::inspect_bytes;
    use crate::model::{
        BinaryFormat, CpuArch, ExecutionStrategy, LanguageKind, RuntimeKind, Subsystem, TargetOs,
    };
    use crate::planner::{
        plan_execution, translate_posix_to_wine_path, translate_windows_to_wsl_path,
        translate_wsl_to_windows_path,
    };
    use crate::polyglot::{compile_rust_to_wasm, supported_languages, translate_source};
    use crate::prefix::{sanitize_prefix_id, PrefixManager, PrefixProfile, RunLogEntry};
    use crate::runner::{build_launch_spec, execute_artifact, RunOptions};
    use crate::wasm_runtime::{run_wasm_bytes, run_wasm_file, WasmRunOptions};
    use std::fs;
    use std::path::Path;

    fn synth_pe(machine: u16, opt_magic: u16, subsystem: u16, is_dll: bool) -> Vec<u8> {
        let mut b = vec![0u8; 0x120];
        b[0] = b'M';
        b[1] = b'Z';
        let pe_off: u32 = 0x80;
        b[0x3C..0x40].copy_from_slice(&pe_off.to_le_bytes());
        let p = pe_off as usize;
        b[p..p + 4].copy_from_slice(b"PE\0\0");
        b[p + 4..p + 6].copy_from_slice(&machine.to_le_bytes());
        let opt_size: u16 = 0x60;
        b[p + 20..p + 22].copy_from_slice(&opt_size.to_le_bytes());
        let chars: u16 = if is_dll { 0x2022 } else { 0x0022 };
        b[p + 22..p + 24].copy_from_slice(&chars.to_le_bytes());
        let opt = p + 24;
        b[opt..opt + 2].copy_from_slice(&opt_magic.to_le_bytes());
        b[opt + 68..opt + 70].copy_from_slice(&subsystem.to_le_bytes());
        b
    }

    fn synth_elf(class64: bool, machine: u16) -> Vec<u8> {
        let mut b = vec![0u8; 64];
        b[0..4].copy_from_slice(b"\x7fELF");
        b[4] = if class64 { 2 } else { 1 };
        b[5] = 1; // little endian
        b[6] = 1;
        b[7] = 3; // Linux ABI
        b[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
        b[18..20].copy_from_slice(&machine.to_le_bytes());
        b
    }

    #[test]
    fn inspeciona_pe_x86_64_x86_e_arm64() {
        let gui64 = inspect_bytes("jogo.exe", &synth_pe(0x8664, 0x020B, 2, false));
        assert_eq!(gui64.format, BinaryFormat::Pe);
        assert_eq!(gui64.target_os, TargetOs::Windows);
        assert_eq!(gui64.arch, CpuArch::X86_64);
        assert_eq!(gui64.subsystem, Subsystem::Gui);
        assert_eq!(gui64.is_64bit, Some(true));

        let cli32 = inspect_bytes("cli.exe", &synth_pe(0x014C, 0x010B, 3, false));
        assert_eq!(cli32.arch, CpuArch::X86);
        assert_eq!(cli32.subsystem, Subsystem::Console);
        assert_eq!(cli32.is_64bit, Some(false));

        let dll_arm = inspect_bytes("mod.dll", &synth_pe(0xAA64, 0x020B, 3, true));
        assert_eq!(dll_arm.arch, CpuArch::Aarch64);
        assert_eq!(dll_arm.subsystem, Subsystem::Library);
    }

    #[test]
    fn inspeciona_elf_x86_64_arm64_e_riscv64() {
        let e64 = inspect_bytes("app_x64", &synth_elf(true, 0x3E));
        assert_eq!(e64.format, BinaryFormat::Elf);
        assert_eq!(e64.target_os, TargetOs::Linux);
        assert_eq!(e64.arch, CpuArch::X86_64);
        assert_eq!(e64.is_64bit, Some(true));

        let earm = inspect_bytes("app_arm", &synth_elf(true, 0xB7));
        assert_eq!(earm.arch, CpuArch::Aarch64);

        let erv = inspect_bytes("app_rv", &synth_elf(true, 0xF3));
        assert_eq!(erv.arch, CpuArch::Riscv64);
    }

    #[test]
    fn diferencia_macho_fat_de_java_class() {
        // Universal Fat Mach-O (2 slices: x86_64 e arm64)
        let mut fat = vec![0u8; 64];
        fat[0..4].copy_from_slice(&0xCAFE_BABEu32.to_be_bytes());
        fat[4..8].copy_from_slice(&2u32.to_be_bytes());
        fat[8..12].copy_from_slice(&0x0100_0007u32.to_be_bytes());
        fat[28..32].copy_from_slice(&0x0100_000Cu32.to_be_bytes());
        let fat_info = inspect_bytes("universal_mac", &fat);
        assert_eq!(fat_info.format, BinaryFormat::MachOFat);
        assert_eq!(fat_info.target_os, TargetOs::MacOs);
        assert_eq!(fat_info.arch, CpuArch::Universal);
        assert_eq!(fat_info.extra_arches, vec![CpuArch::X86_64, CpuArch::Aarch64]);

        // Java .class (CAFEBABE com major version 65)
        let mut jcls = vec![0u8; 16];
        jcls[0..4].copy_from_slice(&0xCAFE_BABEu32.to_be_bytes());
        jcls[4..6].copy_from_slice(&0u16.to_be_bytes());
        jcls[6..8].copy_from_slice(&65u16.to_be_bytes());
        let jinfo = inspect_bytes("Main.class", &jcls);
        assert_eq!(jinfo.format, BinaryFormat::JvmClass);
        assert_eq!(jinfo.language, LanguageKind::Java);
    }

    #[test]
    fn inspeciona_wasm_core_component_apk_e_scripts() {
        let core = inspect_bytes("mod.wasm", b"\x00asm\x01\x00\x00\x00");
        assert_eq!(core.format, BinaryFormat::WasmCore);
        assert_eq!(core.target_os, TargetOs::Wasi);
        assert_eq!(core.arch, CpuArch::Wasm32);

        let comp = inspect_bytes("comp.wasm", b"\x00asm\x0d\x00\x01\x00");
        assert_eq!(comp.format, BinaryFormat::WasmComponent);

        let mut apk = b"PK\x03\x04....AndroidManifest.xml".to_vec();
        let apk_info = inspect_bytes("app.zip", &apk);
        assert_eq!(apk_info.format, BinaryFormat::AndroidApk);
        assert_eq!(apk_info.target_os, TargetOs::Android);
        apk.clear();

        let py = inspect_bytes("script", b"#!/usr/bin/env python3\nprint('ok')\n");
        assert_eq!(py.format, BinaryFormat::Script);
        assert_eq!(py.language, LanguageKind::Python);

        let rs = inspect_bytes("main.rs", b"fn main() {}\n");
        assert_eq!(rs.format, BinaryFormat::SourceCode);
        assert_eq!(rs.language, LanguageKind::Rust);
    }

    #[test]
    fn planeja_matriz_multiplataforma_e_caminhos_wsl() {
        assert_eq!(
            translate_windows_to_wsl_path(r"F:\NAS\Cods\Rust\app"),
            Some("/mnt/f/NAS/Cods/Rust/app".to_string())
        );

        let pe_x64 = inspect_bytes("game.exe", &synth_pe(0x8664, 0x020B, 2, false));
        let linux_wine = simulated_host(TargetOs::Linux, CpuArch::X86_64, &[RuntimeKind::Wine]);
        let plan_wine = plan_execution(&pe_x64, &linux_wine);
        assert!(plan_wine.feasible);
        assert_eq!(plan_wine.strategy, ExecutionStrategy::WineProton);

        let arm_box_wine = simulated_host(
            TargetOs::Linux,
            CpuArch::Aarch64,
            &[RuntimeKind::Box64, RuntimeKind::Wine],
        );
        let plan_box = plan_execution(&pe_x64, &arm_box_wine);
        assert!(plan_box.feasible);
        assert_eq!(plan_box.strategy, ExecutionStrategy::Box64Wine);

        let elf_rv = inspect_bytes(r"F:\NAS\kernel.elf", &synth_elf(true, 0xF3));
        let win_wsl = simulated_host(TargetOs::Windows, CpuArch::X86_64, &[RuntimeKind::Wsl2]);
        let plan_wsl = plan_execution(&elf_rv, &win_wsl);
        assert!(plan_wsl.feasible);
        assert_eq!(plan_wsl.strategy, ExecutionStrategy::Wsl2);
        assert!(plan_wsl
            .command_preview
            .as_deref()
            .unwrap()
            .contains("/mnt/f/NAS/kernel.elf"));

        let comp_wasm = inspect_bytes("tool.wasm", b"\x00asm\x0d\x00\x01\x00");
        let rv_wasmtime = simulated_host(TargetOs::Linux, CpuArch::Riscv64, &[RuntimeKind::Wasmtime]);
        let plan_w = plan_execution(&comp_wasm, &rv_wasmtime);
        assert!(plan_w.feasible);
        assert_eq!(plan_w.strategy, ExecutionStrategy::WasiRuntime);
    }

    #[test]
    fn traducao_caminhos_win_wsl_wine() {
        assert_eq!(
            translate_windows_to_wsl_path(r"F:\NAS\Cods\Rust\app"),
            Some("/mnt/f/NAS/Cods/Rust/app".to_string())
        );
        assert_eq!(
            translate_wsl_to_windows_path("/mnt/c/Users/riva/app.elf"),
            Some(r"C:\Users\riva\app.elf".to_string())
        );
        assert_eq!(
            translate_wsl_to_windows_path("/mnt/f"),
            Some(r"F:\".to_string())
        );
        assert_eq!(
            translate_posix_to_wine_path("/home/riva/game.exe"),
            r"Z:\home\riva\game.exe"
        );
    }

    #[test]
    fn sanitize_prefix_id_bloqueia_path_traversal() {
        assert_eq!(sanitize_prefix_id("jogo-1_ok").unwrap(), "jogo-1_ok");
        assert!(sanitize_prefix_id("").is_err());
        assert!(sanitize_prefix_id("../evil").is_err());
        assert!(sanitize_prefix_id("a/b").is_err());
        assert!(sanitize_prefix_id(r"a\b").is_err());
    }

    #[test]
    fn prefix_manager_cria_persiste_env_logs_e_remove() {
        let base = std::env::temp_dir().join("rivabridge_test_prefix_mgr");
        if base.exists() {
            let _ = fs::remove_dir_all(&base);
        }
        let mgr = PrefixManager::new(base.clone());
        let (cfg, root) = mgr
            .create_or_load("alpha", PrefixProfile::WindowsCompat)
            .unwrap();
        assert_eq!(cfg.id, "alpha");
        assert!(cfg.dxvk_enabled);
        assert!(root.join("drive_c").join("users").join("riva").is_dir());

        let updated = mgr.set_env("alpha", "PROTON_LOG", "1").unwrap();
        assert_eq!(updated.env.get("PROTON_LOG").map(String::as_str), Some("1"));

        mgr.append_run_log(
            "alpha",
            RunLogEntry {
                timestamp_unix_secs: 100,
                artifact: "app.exe".to_string(),
                strategy: ExecutionStrategy::Native,
                exit_code: Some(0),
                timed_out: false,
                duration_ms: 12,
            },
        )
        .unwrap();
        assert_eq!(mgr.read_run_logs("alpha").len(), 1);
        assert_eq!(mgr.list().unwrap().len(), 1);

        mgr.delete("alpha").unwrap();
        assert_eq!(mgr.list().unwrap().len(), 0);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn build_launch_spec_para_proton_box64_wsl_e_rustc() {
        let base = std::env::temp_dir().join("rivabridge_test_spec");
        if base.exists() {
            let _ = fs::remove_dir_all(&base);
        }
        let mgr = PrefixManager::new(base.clone());
        let (cfg, root) = mgr
            .create_or_load("proton_test", PrefixProfile::WindowsCompat)
            .unwrap();

        let pe_x64 = inspect_bytes("game.exe", &synth_pe(0x8664, 0x020B, 2, false));
        let arm_host = simulated_host(
            TargetOs::Linux,
            CpuArch::Aarch64,
            &[RuntimeKind::Box64, RuntimeKind::Wine],
        );
        let plan_box = plan_execution(&pe_x64, &arm_host);
        let spec_box = build_launch_spec(
            &pe_x64,
            Path::new("/games/game.exe"),
            &plan_box,
            &arm_host,
            &cfg,
            &root,
            &RunOptions::default(),
        )
        .unwrap();
        assert_eq!(spec_box.steps.len(), 1);
        assert!(spec_box.steps[0].program.contains("box64"));
        assert!(spec_box.env.contains_key("WINEPREFIX"));
        assert_eq!(spec_box.env.get("DXVK_HUD").map(String::as_str), Some("compiler"));

        let rs_art = inspect_bytes("main.rs", b"fn main() {}\n");
        let rust_host = simulated_host(TargetOs::Windows, CpuArch::X86_64, &[RuntimeKind::Rustc]);
        let plan_rs = plan_execution(&rs_art, &rust_host);
        let spec_rs = build_launch_spec(
            &rs_art,
            Path::new(r"C:\src\main.rs"),
            &plan_rs,
            &rust_host,
            &cfg,
            &root,
            &RunOptions::default(),
        )
        .unwrap();
        assert_eq!(spec_rs.steps.len(), 2);
        assert!(spec_rs.steps[0].program.contains("rustc"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn execucao_real_multilinguagem_python_node_e_rust() {
        let base = std::env::temp_dir().join("rivabridge_test_exec_real");
        if base.exists() {
            let _ = fs::remove_dir_all(&base);
        }
        fs::create_dir_all(&base).unwrap();
        let mgr = PrefixManager::new(base.clone());

        let py_file = base.join("hello.py");
        fs::write(
            &py_file,
            "import os, sys\nprint('PY_OK:' + os.getenv('RIVABRIDGE_TEST', '') + ':' + (sys.argv[1] if len(sys.argv)>1 else ''))\n",
        )
        .unwrap();
        let res_py = execute_artifact(
            &py_file,
            &mgr,
            &RunOptions {
                prefix_id: "real".to_string(),
                args: vec!["arg1".to_string()],
                extra_env: vec![("RIVABRIDGE_TEST".to_string(), "42".to_string())],
                timeout_secs: 15,
                working_dir: None,
                profile: PrefixProfile::Universal,
            },
        )
        .unwrap();
        assert!(res_py.success, "stderr={}", res_py.stderr);
        assert!(res_py.stdout.contains("PY_OK:42:arg1"));

        let js_file = base.join("hello.js");
        fs::write(&js_file, "console.log('JS_OK:' + (process.env.RIVABRIDGE_PREFIX || ''));\n").unwrap();
        let res_js = execute_artifact(
            &js_file,
            &mgr,
            &RunOptions {
                prefix_id: "real".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(res_js.success, "stderr={}", res_js.stderr);
        assert!(res_js.stdout.contains("JS_OK:real"));

        let rs_file = base.join("hello.rs");
        fs::write(
            &rs_file,
            "fn main() { println!(\"RS_OK:{}\", std::env::var(\"RIVABRIDGE_PREFIX\").unwrap_or_default()); }\n",
        )
        .unwrap();
        let res_rs = execute_artifact(
            &rs_file,
            &mgr,
            &RunOptions {
                prefix_id: "real".to_string(),
                timeout_secs: 30,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(res_rs.success, "stderr={}", res_rs.stderr);
        assert!(res_rs.stdout.contains("RS_OK:real"));

        // Timeout real em script Python com sleep longo
        let slow_py = base.join("slow.py");
        fs::write(&slow_py, "import time\ntime.sleep(5)\n").unwrap();
        let res_to = execute_artifact(
            &slow_py,
            &mgr,
            &RunOptions {
                prefix_id: "real".to_string(),
                timeout_secs: 1,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!res_to.success);
        assert!(res_to.timed_out);
        assert_eq!(mgr.read_run_logs("real").len(), 4);

        let _ = fs::remove_dir_all(&base);
    }

    fn push_wasm_leb(out: &mut Vec<u8>, mut val: usize) {
        loop {
            let mut b = (val & 0x7f) as u8;
            val >>= 7;
            if val != 0 {
                b |= 0x80;
            }
            out.push(b);
            if val == 0 {
                break;
            }
        }
    }

    fn push_wasm_section(out: &mut Vec<u8>, id: u8, payload: &[u8]) {
        out.push(id);
        push_wasm_leb(out, payload.len());
        out.extend_from_slice(payload);
    }

    fn push_wasm_name(out: &mut Vec<u8>, s: &str) {
        push_wasm_leb(out, s.len());
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn wasmi_executa_funcao_exportada_e_bloqueia_loop_por_fuel() {
        // Módulo 1: exporta add(i32, i32) -> i32
        let mut add_wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
        push_wasm_section(&mut add_wasm, 1, &[1, 0x60, 2, 0x7f, 0x7f, 1, 0x7f]);
        push_wasm_section(&mut add_wasm, 3, &[1, 0]);
        let mut exp = vec![1];
        push_wasm_name(&mut exp, "add");
        exp.extend_from_slice(&[0, 0]);
        push_wasm_section(&mut add_wasm, 7, &exp);
        push_wasm_section(&mut add_wasm, 10, &[1, 7, 0, 0x20, 0, 0x20, 1, 0x6a, 0x0b]);

        let res = run_wasm_bytes(
            &add_wasm,
            &WasmRunOptions {
                func_name: Some("add".to_string()),
                int_args: vec![15, 27],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(res.return_values, vec!["42".to_string()]);
        assert!(res.fuel_consumed > 0);

        // Módulo 2: loop infinito -> deve parar pelo limite de fuel
        let mut spin_wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
        push_wasm_section(&mut spin_wasm, 1, &[1, 0x60, 0, 0]);
        push_wasm_section(&mut spin_wasm, 3, &[1, 0]);
        let mut s_exp = vec![1];
        push_wasm_name(&mut s_exp, "spin");
        s_exp.extend_from_slice(&[0, 0]);
        push_wasm_section(&mut spin_wasm, 7, &s_exp);
        push_wasm_section(&mut spin_wasm, 10, &[1, 7, 0, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x0b]);

        let err = run_wasm_bytes(
            &spin_wasm,
            &WasmRunOptions {
                func_name: Some("spin".to_string()),
                fuel_limit: 500,
                ..Default::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("fuel"));
    }

    #[test]
    fn wasmi_executa_wasi_fd_write_e_proc_exit() {
        let mut wasi_wasm = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];
        // Type 0: fd_write(4 i32)->i32, Type 1: proc_exit(i32)->(), Type 2: ()->()
        push_wasm_section(
            &mut wasi_wasm,
            1,
            &[3, 0x60, 4, 0x7f, 0x7f, 0x7f, 0x7f, 1, 0x7f, 0x60, 1, 0x7f, 0, 0x60, 0, 0],
        );

        let mut imp = vec![2];
        push_wasm_name(&mut imp, "wasi_snapshot_preview1");
        push_wasm_name(&mut imp, "fd_write");
        imp.extend_from_slice(&[0x00, 0x00]);
        push_wasm_name(&mut imp, "wasi_snapshot_preview1");
        push_wasm_name(&mut imp, "proc_exit");
        imp.extend_from_slice(&[0x00, 0x01]);
        push_wasm_section(&mut wasi_wasm, 2, &imp);

        push_wasm_section(&mut wasi_wasm, 3, &[1, 2]);
        push_wasm_section(&mut wasi_wasm, 5, &[1, 0, 1]);

        let mut exp = vec![2];
        push_wasm_name(&mut exp, "memory");
        exp.extend_from_slice(&[0x02, 0x00]);
        push_wasm_name(&mut exp, "_start");
        exp.extend_from_slice(&[0x00, 0x02]);
        push_wasm_section(&mut wasi_wasm, 7, &exp);

        let body = [
            0x00, 0x41, 0x01, 0x41, 0x10, 0x41, 0x01, 0x41, 0x20, 0x10, 0x00, 0x1a, 0x41, 0x00,
            0x10, 0x01, 0x0b,
        ];
        let mut code = vec![1];
        push_wasm_leb(&mut code, body.len());
        code.extend_from_slice(&body);
        push_wasm_section(&mut wasi_wasm, 10, &code);

        // Data: seg0 @"WASI_OK\n" em 0; seg1 iov (ptr=0, len=8) em 16
        let mut data = vec![2, 0, 0x41, 0x00, 0x0b, 8];
        data.extend_from_slice(b"WASI_OK\n");
        data.extend_from_slice(&[0, 0x41, 0x10, 0x0b, 8]);
        data.extend_from_slice(&0u32.to_le_bytes());
        data.extend_from_slice(&8u32.to_le_bytes());
        push_wasm_section(&mut wasi_wasm, 11, &data);

        let res = run_wasm_bytes(&wasi_wasm, &WasmRunOptions::default()).unwrap();
        assert_eq!(res.exit_code, 0);
        assert_eq!(res.stdout, "WASI_OK\n");
    }

    #[test]
    fn compila_rust_para_wasm_e_executa_no_wasmi_embutido() {
        let base = std::env::temp_dir().join("rivabridge_test_compile_wasm");
        if base.exists() {
            let _ = fs::remove_dir_all(&base);
        }
        fs::create_dir_all(&base).unwrap();
        let src = base.join("soma.rs");
        let out_wasm = base.join("soma.wasm");
        fs::write(
            &src,
            "#[no_mangle]\npub extern \"C\" fn soma(a: i32, b: i32) -> i32 { a + b }\n",
        )
        .unwrap();

        let built = compile_rust_to_wasm(&src, &out_wasm).unwrap();
        assert!(built.size_bytes > 0);
        let res = run_wasm_file(
            &out_wasm,
            &WasmRunOptions {
                func_name: Some("soma".to_string()),
                int_args: vec![20, 22],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(res.return_values, vec!["42".to_string()]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn polyglot_e_omnidrivers_funcionam() {
        assert!(supported_languages().len() >= 12);
        let rep = translate_source("x = 10\nprint(x)\n", LanguageKind::Python, LanguageKind::Rust)
            .unwrap();
        assert!(rep.translated_code.contains("fn main()"));
        assert!(rep.translated_code.contains("let mut x = 10;"));

        let d3d12 = plan_driver_stack(SourceDriverApi::Direct3D12, TargetOs::Linux, CpuArch::Aarch64);
        assert_eq!(d3d12.domain, DriverDomain::Graphics);
        assert!(d3d12
            .translation_chain
            .iter()
            .any(|s| s.contains("VKD3D-Proton")));

        let virtio = plan_driver_stack(SourceDriverApi::Virtio, TargetOs::BareMetal, CpuArch::Riscv64);
        assert!(virtio
            .reference_projects
            .iter()
            .any(|r| r.contains("virtio-drivers")));
        assert!(list_reference_stacks(TargetOs::Windows, CpuArch::X86_64).len() >= 8);
    }
}
