use crate::model::LanguageKind;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Descrição de suporte multiplataforma e alvo WebAssembly para cada linguagem.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LanguageDescriptor {
    pub language: LanguageKind,
    pub name: String,
    pub extensions: Vec<String>,
    pub wasm_target_hint: String,
    pub translation_targets: Vec<LanguageKind>,
    pub notes: String,
}

/// Resultado da compilação de um código Rust para WebAssembly portátil.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WasmBuildResult {
    pub source: String,
    pub output_wasm: String,
    pub size_bytes: u64,
    pub compiler: String,
    pub command: String,
    pub stderr: String,
}

/// Relatório de tradução fonte-a-fonte entre linguagens.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TranslationReport {
    pub from: LanguageKind,
    pub to: LanguageKind,
    pub translated_code: String,
    pub converted_lines: usize,
    pub warnings: Vec<String>,
}

/// Catálogo de linguagens suportadas pelo RivaBridge.
pub fn supported_languages() -> Vec<LanguageDescriptor> {
    vec![
        LanguageDescriptor {
            language: LanguageKind::Rust,
            name: "Rust".to_string(),
            extensions: vec!["rs".to_string()],
            wasm_target_hint: "wasm32-unknown-unknown / wasm32-wasip1".to_string(),
            translation_targets: vec![LanguageKind::Python, LanguageKind::JavaScript],
            notes: "Compila nativo (x86_64/ARM/RISC-V) e para WASM sem GC.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::C,
            name: "C".to_string(),
            extensions: vec!["c".to_string(), "h".to_string()],
            wasm_target_hint: "clang --target=wasm32-wasi / Cosmopolitan APE".to_string(),
            translation_targets: vec![LanguageKind::Rust],
            notes: "Suportado via GCC/Clang ou binários portáteis Cosmopolitan APE.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Cpp,
            name: "C++".to_string(),
            extensions: vec!["cpp".to_string(), "cc".to_string(), "hpp".to_string()],
            wasm_target_hint: "clang++ --target=wasm32-wasi / Emscripten".to_string(),
            translation_targets: vec![LanguageKind::Rust],
            notes: "Compilação nativa ou empacotamento WASI.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Python,
            name: "Python".to_string(),
            extensions: vec!["py".to_string()],
            wasm_target_hint: "componentize-py (WASI 0.2)".to_string(),
            translation_targets: vec![LanguageKind::Rust, LanguageKind::JavaScript],
            notes: "Execução direta via Python e tradução básica para Rust/JS.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::JavaScript,
            name: "JavaScript".to_string(),
            extensions: vec!["js".to_string(), "mjs".to_string(), "cjs".to_string()],
            wasm_target_hint: "jco / ComponentizeJS".to_string(),
            translation_targets: vec![LanguageKind::Rust, LanguageKind::Python],
            notes: "Execução direta no Node.js e tradução básica para Rust/Python.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::TypeScript,
            name: "TypeScript".to_string(),
            extensions: vec!["ts".to_string(), "tsx".to_string()],
            wasm_target_hint: "jco / ComponentizeJS".to_string(),
            translation_targets: vec![LanguageKind::Rust, LanguageKind::JavaScript],
            notes: "Executado via Node --experimental-strip-types.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Go,
            name: "Go".to_string(),
            extensions: vec!["go".to_string()],
            wasm_target_hint: "GOOS=wasip1 GOARCH=wasm go build / TinyGo".to_string(),
            translation_targets: Vec::new(),
            notes: "Suporta WASI preview1 nativamente desde Go 1.21+.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Java,
            name: "Java / JVM".to_string(),
            extensions: vec!["java".to_string(), "jar".to_string(), "class".to_string()],
            wasm_target_hint: "TeaVM / CheerpJ (JVM -> WASM)".to_string(),
            translation_targets: Vec::new(),
            notes: "Bytecode portátil entre qualquer CPU com JVM instalada.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::CSharp,
            name: "C# / .NET".to_string(),
            extensions: vec!["cs".to_string()],
            wasm_target_hint: "dotnet build -p:RuntimeIdentifier=wasi-wasm".to_string(),
            translation_targets: Vec::new(),
            notes: "Execução via .NET multiplataforma ou experimental WASI.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Zig,
            name: "Zig".to_string(),
            extensions: vec!["zig".to_string()],
            wasm_target_hint: "zig build-exe -target wasm32-wasi".to_string(),
            translation_targets: Vec::new(),
            notes: "Cross-compilação nativa para Windows, Linux, macOS, ARM, RISC-V e WASI.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Lua,
            name: "Lua".to_string(),
            extensions: vec!["lua".to_string()],
            wasm_target_hint: "lua-wasm".to_string(),
            translation_targets: Vec::new(),
            notes: "Script leve muito comum em jogos e extensões.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::Shell,
            name: "Shell (POSIX/Bash)".to_string(),
            extensions: vec!["sh".to_string(), "bash".to_string()],
            wasm_target_hint: "busybox-wasm / wsh".to_string(),
            translation_targets: Vec::new(),
            notes: "No Windows roda via WSL2 ou Git Bash.".to_string(),
        },
        LanguageDescriptor {
            language: LanguageKind::PowerShell,
            name: "PowerShell".to_string(),
            extensions: vec!["ps1".to_string()],
            wasm_target_hint: "pwsh multiplataforma (.NET)".to_string(),
            translation_targets: Vec::new(),
            notes: "Automação Windows, Linux e macOS.".to_string(),
        },
    ]
}

#[cfg(not(target_arch = "wasm32"))]
pub fn compile_rust_to_wasm(source_path: &Path, out_wasm: &Path) -> Result<WasmBuildResult, String> {
    use std::fs;
    use std::process::Command;

    if let Some(parent) = out_wasm.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar pasta de saída '{}': {e}", parent.display()))?;
    }

    let args = vec![
        "--target".to_string(),
        "wasm32-unknown-unknown".to_string(),
        "--crate-type".to_string(),
        "cdylib".to_string(),
        "-O".to_string(),
        source_path.display().to_string(),
        "-o".to_string(),
        out_wasm.display().to_string(),
    ];

    let output = Command::new("rustc")
        .args(&args)
        .output()
        .map_err(|e| format!("Falha ao invocar `rustc`: {e}"))?;

    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        return Err(format!("Erro ao compilar Rust para WASM:\n{stderr}"));
    }

    let size_bytes = fs::metadata(out_wasm).map(|m| m.len()).unwrap_or(0);
    Ok(WasmBuildResult {
        source: source_path.display().to_string(),
        output_wasm: out_wasm.display().to_string(),
        size_bytes,
        compiler: "rustc".to_string(),
        command: format!("rustc {}", args.join(" ")),
        stderr,
    })
}

#[cfg(target_arch = "wasm32")]
pub fn compile_rust_to_wasm(
    _source_path: &Path,
    _out_wasm: &Path,
) -> Result<WasmBuildResult, String> {
    Err("Compilação com `rustc` requer host nativo (Desktop/CLI).".to_string())
}

/// Tradutor fonte-a-fonte básico entre Python, JavaScript, C e Rust.
pub fn translate_source(
    source: &str,
    from: LanguageKind,
    to: LanguageKind,
) -> Result<TranslationReport, String> {
    if from == to {
        return Ok(TranslationReport {
            from,
            to,
            translated_code: source.to_string(),
            converted_lines: source.lines().count(),
            warnings: Vec::new(),
        });
    }

    match (from, to) {
        (LanguageKind::Python, LanguageKind::Rust) => Ok(translate_py_to_rust(source)),
        (LanguageKind::JavaScript | LanguageKind::TypeScript, LanguageKind::Rust) => {
            Ok(translate_js_to_rust(from, source))
        }
        (LanguageKind::Python, LanguageKind::JavaScript) => Ok(translate_py_to_js(source)),
        (LanguageKind::JavaScript | LanguageKind::TypeScript, LanguageKind::Python) => {
            Ok(translate_js_to_py(from, source))
        }
        (LanguageKind::C, LanguageKind::Rust) => Ok(translate_c_basic_to_rust(source)),
        _ => Err(format!(
            "Tradução direta {} -> {} ainda não implementada; use WASI/WebAssembly como formato intermediário universal.",
            from.label(),
            to.label()
        )),
    }
}

fn translate_py_to_rust(source: &str) -> TranslationReport {
    let mut warnings = Vec::new();
    let mut body_lines = Vec::new();
    let mut converted = 0usize;

    for (idx, raw) in source.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("#!") {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            body_lines.push(format!("    //{}", comment));
            converted += 1;
            continue;
        }
        if let Some(inner) = strip_call(trimmed, "print") {
            let formatted = format_print_args(inner);
            body_lines.push(format!("    println!({formatted});"));
            converted += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("def ") {
            if let Some(sig) = rest.strip_suffix(':') {
                body_lines.push(format!("    // fn {sig} {{ ... }} (mova definições de função para fora do main se necessário)"));
                warnings.push(format!("Linha {}: assinatura Python `{sig}` requer tipos explícitos em Rust.", idx + 1));
                continue;
            }
        }
        if let Some((lhs, rhs)) = split_simple_assign(trimmed) {
            body_lines.push(format!("    let mut {lhs} = {rhs};"));
            converted += 1;
            continue;
        }
        if trimmed.starts_with("if ") && trimmed.ends_with(':') {
            let cond = trimmed[3..trimmed.len() - 1].trim();
            body_lines.push(format!("    if {cond} {{ /* ... */ }}"));
            warnings.push(format!("Linha {}: bloco condicional Python convertido parcialmente.", idx + 1));
            continue;
        }
        warnings.push(format!("Linha {}: trecho mantido como comentário para revisão -> `{trimmed}`", idx + 1));
        body_lines.push(format!("    // TODO(Rust): {trimmed}"));
    }

    let mut out = String::from("// Gerado pelo RivaBridge Polyglot (Python -> Rust)\nfn main() {\n");
    if body_lines.is_empty() {
        out.push_str("    println!(\"RivaBridge OK\");\n");
    } else {
        for line in body_lines {
            out.push_str(&line);
            out.push('\n');
        }
    }
    out.push_str("}\n");

    TranslationReport {
        from: LanguageKind::Python,
        to: LanguageKind::Rust,
        translated_code: out,
        converted_lines: converted,
        warnings,
    }
}

fn translate_js_to_rust(from: LanguageKind, source: &str) -> TranslationReport {
    let mut warnings = Vec::new();
    let mut body_lines = Vec::new();
    let mut converted = 0usize;

    for (idx, raw) in source.lines().enumerate() {
        let trimmed = raw.trim().trim_end_matches(';');
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("//") {
            body_lines.push(format!("    {trimmed}"));
            converted += 1;
            continue;
        }
        if let Some(inner) = strip_call(trimmed, "console.log") {
            let formatted = format_print_args(inner);
            body_lines.push(format!("    println!({formatted});"));
            converted += 1;
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("const ")
            .or_else(|| trimmed.strip_prefix("let "))
            .or_else(|| trimmed.strip_prefix("var "))
        {
            if let Some((lhs, rhs)) = split_simple_assign(rest) {
                let rs_rhs = rhs.replace('\'', "\"");
                body_lines.push(format!("    let mut {lhs} = {rs_rhs};"));
                converted += 1;
                continue;
            }
        }
        warnings.push(format!("Linha {}: trecho mantido para revisão manual -> `{trimmed}`", idx + 1));
        body_lines.push(format!("    // TODO(Rust): {trimmed}"));
    }

    let mut out = String::from("// Gerado pelo RivaBridge Polyglot (JS/TS -> Rust)\nfn main() {\n");
    for line in body_lines {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("}\n");

    TranslationReport {
        from,
        to: LanguageKind::Rust,
        translated_code: out,
        converted_lines: converted,
        warnings,
    }
}

fn translate_py_to_js(source: &str) -> TranslationReport {
    let mut warnings = Vec::new();
    let mut out = String::from("// Gerado pelo RivaBridge Polyglot (Python -> JavaScript)\n");
    let mut converted = 0usize;

    for (idx, raw) in source.lines().enumerate() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with("#!") {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            out.push_str(&format!("//{comment}\n"));
            converted += 1;
            continue;
        }
        if let Some(inner) = strip_call(trimmed, "print") {
            out.push_str(&format!("console.log({inner});\n"));
            converted += 1;
            continue;
        }
        if let Some((lhs, rhs)) = split_simple_assign(trimmed) {
            let js_rhs = rhs.replace("True", "true").replace("False", "false").replace("None", "null");
            out.push_str(&format!("let {lhs} = {js_rhs};\n"));
            converted += 1;
            continue;
        }
        warnings.push(format!("Linha {}: bloco não trivial comentado -> `{trimmed}`", idx + 1));
        out.push_str(&format!("// TODO(JS): {trimmed}\n"));
    }

    TranslationReport {
        from: LanguageKind::Python,
        to: LanguageKind::JavaScript,
        translated_code: out,
        converted_lines: converted,
        warnings,
    }
}

fn translate_js_to_py(from: LanguageKind, source: &str) -> TranslationReport {
    let mut warnings = Vec::new();
    let mut out = String::from("# Gerado pelo RivaBridge Polyglot (JS/TS -> Python)\n");
    let mut converted = 0usize;

    for (idx, raw) in source.lines().enumerate() {
        let trimmed = raw.trim().trim_end_matches(';');
        if trimmed.is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix("//") {
            out.push_str(&format!("#{comment}\n"));
            converted += 1;
            continue;
        }
        if let Some(inner) = strip_call(trimmed, "console.log") {
            out.push_str(&format!("print({inner})\n"));
            converted += 1;
            continue;
        }
        if let Some(rest) = trimmed
            .strip_prefix("const ")
            .or_else(|| trimmed.strip_prefix("let "))
            .or_else(|| trimmed.strip_prefix("var "))
        {
            if let Some((lhs, rhs)) = split_simple_assign(rest) {
                let py_rhs = rhs.replace("true", "True").replace("false", "False").replace("null", "None");
                out.push_str(&format!("{lhs} = {py_rhs}\n"));
                converted += 1;
                continue;
            }
        }
        warnings.push(format!("Linha {}: bloco não trivial comentado -> `{trimmed}`", idx + 1));
        out.push_str(&format!("# TODO(Python): {trimmed}\n"));
    }

    TranslationReport {
        from,
        to: LanguageKind::Python,
        translated_code: out,
        converted_lines: converted,
        warnings,
    }
}

fn translate_c_basic_to_rust(source: &str) -> TranslationReport {
    let mut warnings = Vec::new();
    let mut body_lines = Vec::new();
    let mut converted = 0usize;

    for (idx, raw) in source.lines().enumerate() {
        let trimmed = raw.trim().trim_end_matches(';');
        if trimmed.is_empty()
            || trimmed.starts_with("#include")
            || trimmed == "int main()"
            || trimmed == "int main(void)"
            || trimmed == "{"
            || trimmed == "}"
            || trimmed == "return 0"
        {
            continue;
        }
        if let Some(inner) = strip_call(trimmed, "printf") {
            let clean = inner.replace("\\n", "");
            body_lines.push(format!("    println!({clean});"));
            converted += 1;
            continue;
        }
        warnings.push(format!("Linha {}: instrução C comentada -> `{trimmed}`", idx + 1));
        body_lines.push(format!("    // TODO(C->Rust): {trimmed}"));
    }

    let mut out = String::from("// Gerado pelo RivaBridge Polyglot (C -> Rust básico)\nfn main() {\n");
    for line in body_lines {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("}\n");

    TranslationReport {
        from: LanguageKind::C,
        to: LanguageKind::Rust,
        translated_code: out,
        converted_lines: converted,
        warnings,
    }
}

fn strip_call<'a>(line: &'a str, fn_name: &str) -> Option<&'a str> {
    let after = line.strip_prefix(fn_name)?.trim_start();
    let inner = after.strip_prefix('(')?.strip_suffix(')')?;
    Some(inner.trim())
}

fn split_simple_assign(line: &str) -> Option<(&str, &str)> {
    if line.contains("==") || line.contains("!=") || line.contains(">=") || line.contains("<=") {
        return None;
    }
    let (lhs, rhs) = line.split_once('=')?;
    let key = lhs.trim();
    if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return None;
    }
    Some((key, rhs.trim()))
}

fn format_print_args(inner: &str) -> String {
    let double_quoted = inner.replace('\'', "\"");
    if double_quoted.starts_with('"') && !double_quoted.contains(',') {
        return double_quoted;
    }
    format!("\"{{:?}}\", ({double_quoted})")
}
