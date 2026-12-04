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

## Note on 8051 Syntax (SDCC vs Keil)
C2Hex uses **SDCC**, which differs slightly from Keil C51 for hardware registers:
- Header: `#include <8051.h>` (instead of `<reg51.h>`)
- Single pin: `__sbit __at (0x90) LED;` or built-in `P1_0` (instead of `sbit LED = P1^0;`)
- Interrupts: `void timer0(void) __interrupt(1)` (instead of `interrupt 1`)

## Build from Source
```powershell
cargo build --release
```

**Output Binary:** `target\release\c2hex.exe`

<p align="center">─────  · ※ ·  ─────</p>