# Excalibur on Windows

Needs: Rust (stable, MSVC), Visual Studio Build Tools (MSVC, CMake, Ninja), the Windows SDK and
a CEF binary distribution. `build-release.ps1` sets up those paths (defaults under `D:\dev`;
override with `-TargetDir`, `-CefPath`, `-WinSdk`), runs the checks, builds release and cleans
intermediate artifacts.

```powershell
powershell -ExecutionPolicy Bypass -File .\Windows\build-release.ps1
```

The app is written to `<TargetDir>\release\excalibur.exe` (default `D:\dev\excalibur-t`).

This folder is a complete Cargo workspace with Windows code only; the OS-specific parts are
each crate's `src/platform/mod.rs`.
