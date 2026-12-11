use crate::model::ExecutionStrategy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_LOG_ENTRIES: usize = 50;

/// Perfil de compatibilidade associado a um prefixo isolado (estilo Proton compatdata).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrefixProfile {
    #[default]
    Universal,
    WindowsCompat,
    LinuxCompat,
    WasiSandbox,
}

impl PrefixProfile {
    pub fn from_id(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "universal" | "default" => Some(Self::Universal),
            "windows" | "win" | "windows_compat" | "proton" => Some(Self::WindowsCompat),
            "linux" | "linux_compat" | "posix" => Some(Self::LinuxCompat),
            "wasi" | "wasm" | "wasi_sandbox" | "sandbox" => Some(Self::WasiSandbox),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Universal => "Universal Multiplataforma",
            Self::WindowsCompat => "Windows Compat (Proton/Wine/DXVK)",
            Self::LinuxCompat => "Linux Compat (WSL2/Box64/QEMU)",
            Self::WasiSandbox => "WASI Sandbox (WebAssembly)",
        }
    }
}

/// Configuração persistida de um prefixo isolado.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrefixConfig {
    pub id: String,
    pub profile: PrefixProfile,
    pub created_unix_secs: u64,
    pub env: BTreeMap<String, String>,
    pub preferred_runner: Option<String>,
    pub dxvk_enabled: bool,
    pub notes: Vec<String>,
}

/// Registro de uma execução no histórico do prefixo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RunLogEntry {
    pub timestamp_unix_secs: u64,
    pub artifact: String,
    pub strategy: ExecutionStrategy,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
}

/// Resumo enxuto de um prefixo existente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrefixSummary {
    pub id: String,
    pub profile: PrefixProfile,
    pub root: String,
    pub env_count: usize,
    pub runs_count: usize,
}

/// Valida o identificador do prefixo contra traversal (`..`, `/`, `\`).
pub fn sanitize_prefix_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return Err("ID do prefixo deve ter entre 1 e 48 caracteres.".to_string());
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(
            "ID do prefixo aceita apenas letras ASCII, dígitos, '_' e '-'.".to_string(),
        );
    }
    Ok(trimmed.to_string())
}

/// Diretório base padrão dos prefixos, sempre fora do código-fonte.
pub fn default_base_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            return PathBuf::from(local).join("RivaBridge");
        }
    }
    #[cfg(not(any(target_os = "windows", target_arch = "wasm32")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("rivabridge");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("rivabridge");
        }
    }
    std::env::temp_dir().join("RivaBridge")
}

pub fn now_unix_secs() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        0
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

/// Gerenciador de prefixos isolados (`<base_dir>/prefixes/<id>`).
#[derive(Debug, Clone)]
pub struct PrefixManager {
    pub base_dir: PathBuf,
}

impl PrefixManager {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    pub fn new_default() -> Self {
        Self::new(default_base_dir())
    }

    pub fn prefixes_dir(&self) -> PathBuf {
        self.base_dir.join("prefixes")
    }

    pub fn prefix_root(&self, id: &str) -> Result<PathBuf, String> {
        let safe = sanitize_prefix_id(id)?;
        Ok(self.prefixes_dir().join(safe))
    }

    fn ensure_layout(root: &Path) -> Result<(), String> {
        for rel in ["drive_c/users/riva", "home", "tmp", "logs"] {
            fs::create_dir_all(root.join(rel))
                .map_err(|e| format!("Falha ao criar estrutura de prefixo em {}: {e}", root.display()))?;
        }
        Ok(())
    }

    pub fn create_or_load(
        &self,
        id: &str,
        profile: PrefixProfile,
    ) -> Result<(PrefixConfig, PathBuf), String> {
        let safe = sanitize_prefix_id(id)?;
        let root = self.prefix_root(&safe)?;
        Self::ensure_layout(&root)?;

        let cfg_path = root.join("prefix.json");
        if cfg_path.is_file() {
            let cfg = self.load_only(&root)?;
            return Ok((cfg, root));
        }

        let cfg = PrefixConfig {
            id: safe,
            profile,
            created_unix_secs: now_unix_secs(),
            env: BTreeMap::new(),
            preferred_runner: None,
            dxvk_enabled: profile == PrefixProfile::WindowsCompat,
            notes: vec![format!("Criado com perfil: {}", profile.label())],
        };
        self.write_config(&root, &cfg)?;
        Ok((cfg, root))
    }

    pub fn load(&self, id: &str) -> Result<(PrefixConfig, PathBuf), String> {
        let safe = sanitize_prefix_id(id)?;
        let root = self.prefix_root(&safe)?;
        let cfg = self.load_only(&root)?;
        Ok((cfg, root))
    }

    fn load_only(&self, root: &Path) -> Result<PrefixConfig, String> {
        let cfg_path = root.join("prefix.json");
        let raw = fs::read_to_string(&cfg_path)
            .map_err(|e| format!("Prefixo não encontrado em '{}': {e}", cfg_path.display()))?;
        serde_json::from_str(&raw)
            .map_err(|e| format!("Configuração inválida em '{}': {e}", cfg_path.display()))
    }

    fn write_config(&self, root: &Path, cfg: &PrefixConfig) -> Result<(), String> {
        let json = serde_json::to_string_pretty(cfg)
            .map_err(|e| format!("Erro ao serializar prefixo: {e}"))?;
        fs::write(root.join("prefix.json"), json)
            .map_err(|e| format!("Erro ao salvar prefix.json: {e}"))
    }

    pub fn save(&self, cfg: &PrefixConfig) -> Result<(), String> {
        let root = self.prefix_root(&cfg.id)?;
        Self::ensure_layout(&root)?;
        self.write_config(&root, cfg)
    }

    pub fn set_env(&self, id: &str, key: &str, value: &str) -> Result<PrefixConfig, String> {
        let clean_key = key.trim();
        if clean_key.is_empty() || clean_key.contains('=') || clean_key.contains('\0') {
            return Err("Nome de variável inválido (não pode ser vazio nem conter '=').".to_string());
        }
        let (mut cfg, root) = self.load(id)?;
        cfg.env.insert(clean_key.to_string(), value.to_string());
        self.write_config(&root, &cfg)?;
        Ok(cfg)
    }

    pub fn list(&self) -> Result<Vec<PrefixSummary>, String> {
        let dir = self.prefixes_dir();
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let entries = fs::read_dir(&dir)
            .map_err(|e| format!("Falha ao listar '{}': {e}", dir.display()))?;
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let root = entry.path();
            if !root.is_dir() || !root.join("prefix.json").is_file() {
                continue;
            }
            if let Ok(cfg) = self.load_only(&root) {
                let runs_count = self.read_run_logs_at(&root).len();
                out.push(PrefixSummary {
                    id: cfg.id,
                    profile: cfg.profile,
                    root: root.display().to_string(),
                    env_count: cfg.env.len(),
                    runs_count,
                });
            }
        }
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }

    pub fn append_run_log(&self, id: &str, entry: RunLogEntry) -> Result<(), String> {
        let root = self.prefix_root(id)?;
        Self::ensure_layout(&root)?;
        let mut logs = self.read_run_logs_at(&root);
        logs.push(entry);
        if logs.len() > MAX_LOG_ENTRIES {
            let excess = logs.len() - MAX_LOG_ENTRIES;
            logs.drain(..excess);
        }
        let json = serde_json::to_string_pretty(&logs)
            .map_err(|e| format!("Erro ao serializar logs: {e}"))?;
        fs::write(root.join("logs").join("history.json"), json)
            .map_err(|e| format!("Erro ao gravar history.json: {e}"))
    }

    pub fn read_run_logs(&self, id: &str) -> Vec<RunLogEntry> {
        match self.prefix_root(id) {
            Ok(root) => self.read_run_logs_at(&root),
            Err(_) => Vec::new(),
        }
    }

    fn read_run_logs_at(&self, root: &Path) -> Vec<RunLogEntry> {
        let log_path = root.join("logs").join("history.json");
        let Ok(raw) = fs::read_to_string(log_path) else {
            return Vec::new();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let root = self.prefix_root(id)?;
        if !root.exists() {
            return Err(format!("Prefixo '{id}' não existe."));
        }
        fs::remove_dir_all(&root)
            .map_err(|e| format!("Falha ao remover prefixo '{}': {e}", root.display()))
    }
}
