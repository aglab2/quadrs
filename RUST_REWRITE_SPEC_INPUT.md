# Quad64 Rust Rewrite Specification

## Problem Statement

Quad64 is a legacy C#/.NET Framework Windows Forms application where ROM parsing, SM64 format logic, binary patching, rendering, and UI behavior are tightly coupled. This makes maintenance, testing, and evolution difficult.

The rewrite will move Quad64 to Rust while preserving current editing behavior first, then improving architecture and reliability.

## Solution Overview

Build a Rust workspace with a strict boundary between reusable infrastructure, SM64-specific logic, and UI.

### Crate layout

- `quad64-core`
  - Generic binary/IO infrastructure:
    - file read/write
    - endian conversion helpers
    - patch/write-mask primitives
    - shared error/result types
    - common serialization helpers
  - No SM64 domain models.
  - No segment-bank ownership.

- `quad64-sm64`
  - All SM64-specific models and behavior:
    - ROM region/type detection
    - segment banks
    - level/area/object/warp models
    - LevelScript, GeoLayout, Fast3D, Behavior parsing and dump generation
    - MIO0 handling including fake-MIO0 compatibility paths
    - object combo/behavior name/preset mapping
    - texture format encode/decode for currently supported formats
    - ROM mutation rules for objects, warps, and related data

- `quad64-app`
  - Desktop application shell.
  - Calls service APIs from `quad64-sm64`.
  - No direct binary patching from UI widgets/events.

- Optional `quad64-cli`
  - Headless inspect/diff/patch workflows for regression and automation.

## Service Seam

Expose one primary high-level service API from `quad64-sm64` and make it the main seam for UI integration and testing. It must support:

- opening ROMs
- reading ROM metadata
- loading/switching level and area
- listing/editing objects and warps
- texture operations
- script dump generation
- save/save-as with selectable target endianness

## Required Parity Scope

Initial rewrite must preserve current Quad64 behavior for:

1. ROM formats: `.z64`, `.v64`, `.n64`
2. Region handling: NA/EU/JP/JS/IQue
3. Vanilla vs extended ROM behavior
4. Object editing:
   - regular objects
   - macro objects
   - special objects
5. Warp editing:
   - normal warps
   - painting warps
   - instant warps
6. Script parsing/dumps:
   - level scripts
   - GeoLayout
   - Fast3D
   - behavior scripts
7. Texture editing paths currently supported by Quad64
8. Save behavior:
   - save in place
   - save as with chosen endian output
   - unsaved-change awareness
9. Settings JSON load and persistence behavior (dark/light theme preference stored as a setting; no custom JSON theme palette format)

## Implementation Decisions

1. Behavior parity is prioritized over UI redesign.
2. Errors must be explicit and typed (I/O, invalid ROM, unsupported command/format, validation).
3. Unknown/unsupported command data must not be silently destroyed when possible.
4. Output should be deterministic where feasible (dumps and JSON).
5. Runtime state should be explicit and testable; minimize global mutable state.
6. UI and ROM mutation logic must remain separated by service boundaries.
7. **Desktop UI framework:** `quad64-app` uses **egui** for widgets, **eframe** as the app shell, and **wgpu** as the rendering backend (eframe's default). The 3D viewport is a custom wgpu render pass injected via `egui_wgpu::Callback`, sharing eframe's wgpu device. See `docs/adr/0001-egui-eframe-wgpu-desktop-framework.md`.

## Testing Decisions

1. Validate external behavior, not implementation details.
2. Use golden ROM fixtures across regions and ROM types.
3. Require parse → mutate → save → reopen round-trip checks.
4. Use byte-diff assertions for known object/warp edits.
5. Snapshot test script dump outputs.
6. Include edge-case compatibility tests for:
   - fake MIO0 detection path
   - segment 0x02/0x15 initialization behavior
   - extra/unknown level IDs

## Delivery Phases

1. **Phase 1: Headless parity foundation**
   - implement `quad64-core` and `quad64-sm64`
   - fixture-based regression validation
2. **Phase 2: Minimal usable desktop app**
   - load ROM, select level/area, edit objects/warps, save
3. **Phase 3: Viewer/camera parity**
   - 3D viewing, selection, transform workflows
4. **Phase 4: Texture editor + script dump parity**
5. **Phase 5: hardening and beta readiness**

## Out of Scope (initial rewrite)

- net-new ROM hacking features beyond current Quad64 workflows
- plugin system
- collaboration/network features
- support for non-SM64 games
