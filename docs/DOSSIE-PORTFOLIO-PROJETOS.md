# Dossiê Técnico do Portfólio — Ecossistema Rust (RRS, RivaOS & RivaBridge / OmniDrivers)

Documento factual de apresentação técnica para programas de apoio a desenvolvedores, estudantes e projetos open source (ex.: **Google AI Studio**, **Gemini for Students**, **Google Developer Program**, **Google for Startups Cloud Program**).

---

## 1. Autor e Foco
- **Autor:** Fabricio Riva (`fabricioriva98@gmail.com`) — estudante de Química Ambiental na **UTFPR Campus Curitiba**, atuando em automação de dados e desenvolvimento de sistemas em **Rust**.
- **Objetivo técnico:** construir ferramentas open source em **Rust** para educação em programação segura de sistemas, lojas verificadas de software aberto, sistemas operacionais leves multi-arquitetura e camadas universais de compatibilidade/portabilidade.

---

## 2. Projetos Entregues (Escritos em Rust)

### A. RRS (`rrs-store` + `rrs-engine`) — Loja Verificada & Estúdio Educacional Rust
- **O que resolve:** reduz atrito para iniciantes em programação de sistemas e distribuição open source segura.
- **Capacidades implementadas:**
  - Catálogo curado (`catalog.json` com **209 aplicativos**, verificação criptográfica SHA-256, checagem de assinatura/attestation e escaneamento Windows Defender).
  - Persistência unificada em SQLite (`gitstore.db`), gerenciador de downloads em fila, rastreamento de tempo de uso, leitura nativa do Registro Windows (`winreg`) e integração com Winget e launchers de jogos.
  - **Estúdio Rust separado:** tradutor C/C++ → Rust (modo seguro e FFI), 30 lições interativas, biblioteca com 122 módulos std/crates + 21 capítulos do Rust Book e IDE Cargo.

### B. RivaOS (`os-core`, `os-desktop`, `os-wasm`, `os-lite`, `os-kernel`) — SO Retrô & Multi-Arquitetura
- **O que resolve:** executar um ambiente de área de trabalho leve, educacional e completo em **Desktop nativo**, **Navegador (WebAssembly + PWA)**, **hardware ARM/RISC-V de baixa RAM** e **bare-metal `#![no_std]`**.
- **Arquiteturas e componentes:**
  - `os-desktop` (`RivaOS.exe`): Windows 11 nativo via `tao` + `wry` (WebView2 isolado), protocolo assíncrono e telemetria real (`sysinfo`).
  - `os-wasm` (`web/pkg/`): roda 100% no navegador via WebAssembly + IndexedDB (`storage.js`) + PWA offline (`sw.js`).
  - `os-lite` (`riva-lite`): binário enxuto (< 1 MB) com TUI ANSI, cota de RAM configurável (`--low-ram`), micro-servidor HTTP endurecido (`413`, `431`, `503`, timeouts, `/health`) e cross-check verificado para `riscv64`, `aarch64` e `armv7` (`musl`).
  - `os-kernel` (`#![no_std]` / `#![no_main]`): microkernel sem alocador dinâmico gerando imagens ELF `riscv64` (`28,5 KB`) e `aarch64` (`88,3 KB`) com VFS estático, drivers seriais MMIO, filtro ANSI e timer em hardware (`rdtime` / `cntpct_el0`).

### C. RivaBridge (`bridge-core` + `bridge-cli`) — Rumo ao OmniBridge & OmniDrivers
- **O que resolve:** inspeção, planejamento de compatibilidade e execução isolada multiplataforma e multilinguagem, inspirado em Wine/Proton, Box64/FEX-Emu, DXVK/VKD3D-Proton, `wgpu`, `virtio-drivers` e WebAssembly/WASI.
- **Capacidades implementadas e integradas ao RivaOS (`AppKind::Bridge`):**
  - Parsers puros de **PE/PE32+**, **ELF**, **Mach-O / Universal Fat**, **Java `.class`/`.jar`**, **Android `.apk`**, **WebAssembly Core / Component Model (WASI 0.2)** e scripts/fontes.
  - Sonda automática de 24 runtimes/tradutores (`doctor`) + gerenciador de prefixos isolados estilo `compatdata` (`prefix`) + executor com timeout e captura de logs (`run`).
  - Motor **WebAssembly / WASI preview1** embutido em Rust puro (`wasmi` com `consume_fuel`), compilação `rustc -> wasm32`, tradutor poliglota básico e planejador **OmniDrivers** para pilhas de GPU, Áudio, Entrada e VirtIO.

---

## 3. Evidências Objetivas de Verificação (Reproduzíveis via CI)
- **Workspace RivaOS (8 crates + `os-kernel`):** mais de 175 testes unitários e de integração passando com `cargo test`, `cargo clippy --all-targets -- -D warnings` com saída `0`, além de autotestes automatizados de API e Desktop (`RivaOS.exe --self-test` e `RivaOS-Lite.exe --self-test`).
- **Workspace RivaBridge (2 crates):** 15 testes unitários/integração passando (incluindo execução real Python, Node.js, `rustc` e `wasmi` com WASI `fd_write`), `cargo clippy -- -D warnings` limpo e cross-check OK em `wasm32`, `riscv64`, `aarch64` e `armv7`.
- **Licença:** MIT (`LICENSE` em ambos os repositórios).

---

## 4. Como Usar Este Dossiê nos Programas Oficiais do Google
Este documento contém apenas métricas técnicas e públicas dos projetos (sem segredos ou dados pessoais extras) e pode ser anexado/resumido ao se inscrever em:
1. **Google AI Studio (Free Tier & Billing/Credits):** https://aistudio.google.com/
2. **Gemini for Students (verificação acadêmica via SheerID com vínculo universitário):** https://gemini.google/students/
3. **Google Developer Program:** https://developers.google.com/program
4. **Google for Startups Cloud Program (para projetos que evoluírem para startup):** https://cloud.google.com/startup
