# Pesquisa Técnica: Arquitetura OmniBridge & OmniDrivers (GitHub / Ecossistema Aberto)

Levantamento de projetos reais no GitHub e ecossistemas abertos analisados para servir de base ao **RivaBridge** (rumo ao **OmniBridge**) e ao **OmniDrivers**, com integração ao **RivaOS**.

---

## 1. Camada de Compatibilidade de SO & CPU ("OmniBridge")

1. **Valve Proton / Wine** (`ValveSoftware/Proton`, `wine-mirror/wine`)
   - Como funciona: traduz chamadas Win32/NT para POSIX/Linux em user-space e isola cada aplicação em um prefixo (`compatdata` / `WINEPREFIX`).
   - Como aplicamos no RivaBridge: `PrefixManager` em `crates/bridge-core/src/prefix.rs` espelha o modelo `compatdata` com perfis (`WindowsCompat`, `LinuxCompat`, `WasiSandbox`, `Universal`), variáveis isoladas e histórico de execução.
2. **Box64 / FEX-Emu** (`ptitSeb/box64`, `FEX-Emu/FEX`)
   - Como funcionam: tradutores dinâmicos JIT user-space que executam binários `x86`/`x86_64` sobre CPUs `ARM64` ou `RISC-V 64` aproveitando bibliotecas nativas do host (e combinam com Wine para rodar `.exe` Windows em ARM64/RISC-V).
   - Como aplicamos no RivaBridge: `planner.rs` e `runner.rs` combinam `Box64Wine` / `FexWine` / `QemuUser` automaticamente conforme os binários detectados no `doctor`.
3. **Cosmopolitan APE (Actually Portable Executable)** (`jart/cosmopolitan`)
   - Como funciona: formato poliglota que embute shell POSIX + cabeçalho PE + ELF em um único executável multiplataforma.
4. **Wasmi & Wasmtime / WASI 0.2 Component Model** (`wasmi-labs/wasmi`, `bytecodealliance/wasmtime`)
   - Por que adotamos **`wasmi`** no `RivaBridge`: 100% Rust puro, compila inclusive para `wasm32`, `ARMv7`, `ARM64` e `RISC-V 64` sem dependências C externas, suporta `fuel metering` (impede loops infinitos) e funções host `wasi_snapshot_preview1` em memória.

---

## 2. Camada Universal de Drivers ("OmniDrivers")

Um sistema de tradução universal não escreve drivers proprietários de kernel para cada placa física em todos os SOs; ele usa **abstrações de API + driver paravirtual padrão**:

1. **Gráficos em User-Space:**
   - **DXVK** (`doitsujin/dxvk`): Direct3D 8/9/10/11 → Vulkan.
   - **VKD3D-Proton** (`HansKristian-Work/vkd3d-proton`): Direct3D 12 → Vulkan.
   - **Mesa Zink** (Mesa3D): OpenGL completo → Vulkan.
   - **MoltenVK** (`KhronosGroup/MoltenVK`): Vulkan → Apple Metal.
   - **`wgpu`** (`gfx-rs/wgpu`): API unificada segura em Rust (WebGPU) que roda sobre Vulkan, DX12, Metal, OpenGL ES e navegador (WebGPU/WebGL2).
2. **Áudio e Entrada em User-Space:**
   - **`cpal`** (`RustAudio/cpal`): camada única em Rust para WASAPI (Windows), PipeWire/ALSA (Linux) e CoreAudio (macOS).
   - **SDL3 / `gilrs`** (`libsdl-org/SDL`, `Arvamer/gilrs`): unificação de gamepads XInput/HID/evdev.
3. **Drivers Universais de Hardware Virtual / Bare-Metal (`os-kernel` do RivaOS):**
   - **`rcore-os/virtio-drivers`** (`#![no_std]` em Rust) + backends **`rust-vmm/vhost-device`** (`virtio-gpu`, `virtio-snd`, `virtio-input`, `virtio-blk`, `virtio-net`): em vez de escrever dezenas de drivers para hardware legado, o microkernel implementa VirtIO uma única vez e ganha vídeo 2D/3D, som, mouse/teclado, disco e rede em QEMU, KVM, crosvm e hipervisores baseados em `rust-vmm`.

---

## 3. Evolução Direta para o RivaOS

- **Etapa 4 (Integração no RivaOS):** levar `bridge-core` para dentro do workspace do `RivaOS` (`AppKind::Bridge`) permitindo inspecionar binários, gerenciar prefixos, rodar scripts/WASM no `wasmi` embutido e consultar os planos do **OmniDrivers** direto pela interface gráfica retrô.
- **Evolução futura do microkernel `crates/os-kernel`:** incorporar `virtio-drivers` (`#![no_std]`) para evoluir do console serial UART atual para framebuffer gráfico, disco, áudio e entrada em RISC-V 64 / ARM64.
