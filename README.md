# C2Hex

Portable, zero-admin Windows GUI to compile 8051 C source files into Intel `.hex` files for Proteus and hardware programmers.

## Features
- **Drag & Drop Compilation:** Drop a `.c` file (or browse), click **COMPILE TO HEX**, and paste (`Ctrl+V`) the auto-copied `.hex` path straight into Proteus (`AT89C51` → Program File).
- **Zero-Admin Isolated SDCC Manager:** One-click download and setup of SDCC 4.6.0 inside `%LOCALAPPDATA%\C2Hex`—no administrator privileges, no `PATH` modifications, and no interference with existing installs.
- **Thorough Uninstall:** Removes all isolated toolchain files and `HKCU\Software\C2Hex` registry keys cleanly.
- **Clean Output:** Automatically cleans intermediate compiler files (`.ihx`, `.asm`, `.lst`, `.rel`, etc.) and saves preferences (Dark Mode, output folder) in `config.json`.

## Quick Start
1. Download `c2hex.exe` from the [Releases](../../releases) page (no installer required).
2. Run `c2hex.exe`, open the **SDCC Manager** tab, and click **Install SDCC (Isolated)**.
3. Switch to the **Compiler** tab, drop your `.c` file, and click **COMPILE TO HEX**.

## Syntax Modes (SDCC & Experimental Keil C51)
- **SDCC (Default):** Compiles standard SDCC 8051 C directly (`<8051.h>`, `__sbit`, `__interrupt(n)`).
- **Keil (Experimental):** Auto-translates common Keil C51 syntax into SDCC on a temporary copy without modifying your `.c` file:
  - Headers: `<reg51.h>`, `<reg52.h>`, `<at89x51.h>`, `<at89s52.h>`, `<intrins.h>`, `<absacc.h>`
  - Declarations: `sfr`, `sfr16`, `sbit`, `_at_`, `code`/`xdata`/`idata`/`pdata`/`bdata`/`bit`, `interrupt n`, `using n`, `reentrant`
  - Delay loops: preserves empty `for` and countdown `while` loops against SDCC optimization

## Build from Source
```powershell
cargo build --release
```

**Output Binary:** `target\release\c2hex.exe`

<p align="center">─────  · ※ ·  ─────</p>