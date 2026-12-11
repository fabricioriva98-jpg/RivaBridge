# RivaBridge

Orquestrador **OmniBridge & OmniDrivers** multiplataforma e multilinguagem em Rust, projetado para rodar como ferramenta independente e integrado ao **RivaOS**.

## Etapas do Projeto
1. **Etapa 1 (Concluída — v0.1.0):** Núcleo `bridge-core` (`inspect`, `doctor`, `plan`) e CLI `riva-bridge`.
2. **Etapa 2 (Concluída — v0.2.0):** Prefixos isolados estilo `compatdata` (`prefix`), tradução de caminhos (`Windows ↔ WSL2`, `POSIX → Wine`) e executor real (`run`).
3. **Etapa 3 (Atual — v0.3.0):**
   - Motor **WebAssembly / WASI preview1** embutido em Rust puro (`wasmi` com controle de combustível e captura de `stdout`/`stderr`).
   - Compilador `rustc -> wasm32` (`compile-wasm`) e tradutor fonte-a-fonte básico (`translate` Python/JS/C/Rust).
   - Fundação **OmniDrivers** (`drivers`) + [pesquisa técnica de referências GitHub](docs/PESQUISA-OMNIBRIDGE-OMNIDRIVERS.md).
4. **Etapa 4:** Integração nativa como aplicativo no **RivaOS** (Desktop Windows 11, Web/WASM e `os-lite`).
5. **Etapa 5:** CI e publicação dos repositórios `RivaOS` e `RivaBridge` no GitHub.

## Exemplos de uso
```powershell
.\build-bridge.ps1
.\RivaBridge.exe --self-test
.\RivaBridge.exe drivers --os linux --arch aarch64
.\RivaBridge.exe compile-wasm .\meu_modulo.rs --out .\meu_modulo.wasm
.\RivaBridge.exe wasm .\meu_modulo.wasm --func soma --arg 20 --arg 22
.\RivaBridge.exe translate .\script.py --to rust
```
