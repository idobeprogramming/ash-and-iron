# Ash & Iron

A 3D Souls-like written in Rust and rendered entirely in ASCII characters, with real-time ray tracing on the GPU (wgpu) and native gamepad support.

![Ash & Iron title screen with the ray tracing mode and quality options](docs/screenshots/title-screen.jpg)

![In-game third-person view: the player in front of the Pantheon of the Mirror, with HP, FP and stamina bars and the FPS counter](docs/screenshots/gameplay.jpg)

*Screenshots taken in the native GPU window (AMD Radeon RX 6600, Vulkan, hybrid ray tracing at medium quality, about 59 FPS).*

## Features

- 3D renderer that draws the scene as ASCII characters, in a native GPU window or in a terminal.
- Real-time ray tracing on the GPU (hybrid or full: shadows, reflections, ambient occlusion), with a CPU software fallback.
- Souls-like combat: light and heavy attacks, guard, parry, dodge roll with i-frames, lock-on, weapon arts and spells.
- Open world with dungeons, weather, a day/night cycle, NPCs and a world map.
- Character creation with a live 3D class preview, multiple save profiles and automatic saves.
- Headless mode, scripted inputs and JSON benchmarks for automated testing.

## Build and run

Requires a recent stable Rust toolchain.

```powershell
cargo run --release
```

Useful options (`--help` lists them all):

| Option | Effect |
| --- | --- |
| `--rt-mode off\|hybrid\|full` | Ray tracing mode (default `hybrid`) |
| `--rt-quality low\|medium\|high` | Ray tracing quality (default `medium`) |
| `--max-fps <N>` | Frame rate cap (`0` = unlocked) |
| `--terminal` | Play in the console instead of the GPU window |
| `--bench --frames <N>` | Headless 3D + ray tracing benchmark, JSON output |

## Controls

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Move / camera | WASD / arrows | Left / right stick |
| Light / heavy attack | J / K | RB / RT |
| Guard / parry | L or Shift / U | LB / LT |
| Dodge roll, sprint | Space | B |
| Lock-on | Tab | R3 |
| Interact | E | A |
| Quick item | R or F | X |
| Inventory and settings | Esc or I | Start |
| Fullscreen / ASCII cell size | F11 / + and - | |

## Tests

```powershell
cargo test
```

End-to-end scenarios driven through the headless mode are in `e2e_tests/`.
