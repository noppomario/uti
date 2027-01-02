# ADR records

See the [index](README.md).

---

## ADR-001

### Use Biome instead of ESLint + Prettier

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Need a linter and formatter for TypeScript/React code. Traditional choice is ESLint + Prettier.

### Decision

Use Biome (Rust-based, single tool) instead of ESLint + Prettier.

### Rationale

- **Performance**: 25-100x faster than ESLint + Prettier
- **Simplicity**: Single tool instead of two
- **Modern**: Built for modern JavaScript/TypeScript
- **Project size**: Small project, simpler tooling is better

### Consequences

**Positive**:

- Much faster linting and formatting
- Simpler configuration (one config file)
- Better VSCode integration

**Negative**:

- Fewer plugins available vs ESLint ecosystem
- Smaller community (but growing rapidly)

---

## ADR-002

### Do NOT use oxlint/oxfmt/tsgo

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Zenn article suggested oxlint, oxfmt, and tsgo for maximum performance.

### Decision

Stay with current tooling (Biome + tsc + esbuild).

### Rationale

- **Project scale**: Only 77 lines of TypeScript
- **Stability**: tsgo is still in preview, unstable
- **No bottleneck**: Current tools are already fast enough
- **Simplicity**: Fewer tools = easier maintenance
- **YAGNI**: Don't optimize what's not a problem

### Consequences

**Positive**:

- Stable, proven tools
- Simpler setup
- Lower learning curve

**Negative**:

- Slightly slower than bleeding-edge tools (but not noticeable at this scale)

**Reconsider when**:

- Project grows to 50+ files
- Type checking takes >30 seconds
- CI time becomes a bottleneck
- tsgo reaches stable release

---

## ADR-003

### No complex folder structure

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Typical React projects use feature-based or layered folder structures.

### Decision

Keep flat structure in `src/` directory.

### Current Structure

```text
src/
├── App.tsx
├── main.tsx
└── index.css
```

### Rationale

- **YAGNI**: Only 3 files, no need for structure
- **Clarity**: Everything is immediately visible
- **Refactorable**: Easy to reorganize when needed

### Consequences

**Positive**:

- Zero cognitive overhead
- No time wasted on "where does this go?"
- Easy to understand for new contributors

**Negative**:

- Will need refactoring if project grows

**Reconsider when**:

- 5+ React components
- Multiple custom hooks
- Shared utilities needed
- Multiple features/pages

---

## ADR-004

### D-Bus for daemon-to-app communication

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Need IPC between root daemon (evdev access) and user-level Tauri app.

### Decision

Use D-Bus session bus.

### Rationale

- **Linux standard**: Well-supported on GNOME/Wayland
- **Security**: Proper permission separation
- **Reliability**: Proven technology
- **zbus library**: Excellent Rust support

### Alternatives Considered

1. **Unix socket**: More complex permission handling
2. **TCP localhost**: Overkill for local IPC
3. **Shared memory**: Too complex for simple signals

### Consequences

**Positive**:

- Proper security boundaries
- Standard Linux approach
- Easy to debug with `dbus-monitor`

**Negative**:

- D-Bus not available on Windows
- Adds dependency on system D-Bus daemon

---

## ADR-005

### Remove all personal information from commits

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Repository initially contained personal names in code, commits, and documentation.

### Decision

Rewrite git history and remove all personal identifiable information.

### Changes Made

- Removed author names from code
- Changed "うちお (@uchiwo)" to "Anonymous"
- Updated all D-Bus interfaces to use `io.github.noppomario.uti`
- Rewrote commit history

### Rationale

- Privacy concerns
- Professional presentation
- Easier to transfer ownership if needed

### Consequences

**Positive**:

- Clean, professional codebase
- Privacy protected

**Negative**:

- Lost original commit history
- Force-pushed to remote

---

## ADR-006

### English-only for all code and documentation

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Original code contained Japanese comments and documentation.

### Decision

Translate everything to English.

### Rationale

- **International collaboration**: English is lingua franca of programming
- **Tool compatibility**: Better IDE/AI support
- **Best practice**: Standard in open source

### Consequences

**Positive**:

- Accessible to international contributors
- Better tooling support
- Professional standard

**Negative**:

- None (Japanese UI text can be added later for localization)

---

## ADR-007

### Target Linux only (for now)

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Tauri supports Windows, macOS, and Linux. evdev is Linux-only.

### Decision

Focus on Linux (Fedora 43 GNOME/Wayland) for initial release.

### Rationale

- **evdev**: Linux-specific API
- **D-Bus**: More common on Linux
- **Focus**: Better to do one platform well
- **Future**: Can add Windows support later with different backend

### Windows Support Plan (Future)

- Replace evdev with Windows low-level keyboard hooks
- Replace D-Bus with TCP localhost or named pipes
- Use conditional compilation (`#[cfg(target_os)]`)

### Consequences

**Positive**:

- Simpler initial implementation
- Can optimize for Linux

**Negative**:

- Limited audience
- Future refactoring needed for Windows

---

## ADR-008

### Monorepo task architecture with workspace-first design

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Project has three workspaces (frontend, tauri, daemon). Need standardized task
execution across workspaces with CI/local parity.

### Decision

Use **workspace-first naming** pattern `[workspace]:[task]`:

- Workspaces: `frontend`, `tauri`, `daemon`, `app`, `rust`, `all`
- Tasks: `format`, `lint`, `typecheck`, `build`, `test`, `all`

Root `package.json` as task runner with `npm-run-all` for parallel execution.
Rust workspace (`Cargo.toml`) for unified Rust management.

### Rationale

- Workspace-centric thinking: `bun run daemon:all`
- Selective execution: Only run tasks for modified workspace
- CI/local parity: Same `ci:local` command everywhere
- Parallel execution: Independent workspaces run concurrently

### Consequences

**Positive**:

- Clear task naming
- Fast selective execution
- CI and local perfectly aligned

**Negative**:

- Requires bun/npm installed
- Learning curve for naming convention

---

## ADR-009

### Pre-commit quality gate with ci:local requirement

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Need to prevent low-quality commits while maintaining fast workflow.

### Decision

Two-layer quality gate:

1. **Automatic**: Pre-commit hook formats and lints staged files
2. **Manual**: Developers run `bun run ci:local` before significant commits

### Rationale

- Automatic formatting prevents unformatted code
- Full `ci:local` check too slow for every commit
- Trust developers for comprehensive checks
- CI still catches everything if forgotten

### Consequences

**Positive**:

- Fast commits for small changes
- Automatic formatting
- Reduced CI failures

**Negative**:

- Developers might forget `ci:local`
- Requires discipline

**Reconsider when**:

- CI failure rate exceeds 20%

---

## ADR-010

### Adopt Vitest for testing with TDD methodology

**Date**: 2025-12-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Project had no automated tests. Need to establish testing infrastructure with
TDD methodology for future development.

Two main options considered:

1. **Bun native test runner** - Zero additional dependencies, ultra-fast
2. **Vitest** - Mature ecosystem, Vite integration

### Decision

Use **Vitest** for frontend testing, standard `cargo test` for Rust.
Require **Test-Driven Development (TDD)** for all new code.

### Rationale

#### Why Vitest over Bun Test (2025 analysis)

**Test Isolation (Critical for TDD)**:

- Vitest: Complete isolation between test suites (default)
- Bun Test: Shared global state, mocks leak between tests

**Ecosystem Maturity**:

- Vitest: Full IDE integration, browser mode, sharding, type testing
- Bun Test: Limited IDE support, experimental coverage

**Vite Ecosystem Consistency**:

- Already using Vite (Tauri recommended)
- Vitest shares `vite.config.ts` configuration
- Same plugin ecosystem

**Production Readiness**:

- Vitest: Battle-tested, recommended by Evan You (Vite creator)
- Bun Test: Production-ready for internal tools, but isolated testing issues remain

#### Why NOT Bun Test

- Global state leakage breaks TDD reliability
- No IDE integration for watch mode debugging
- Coverage reporting still basic (CLI-only output)

#### Oxc Ecosystem Consideration

- oxfmt/oxlint (Dec 2025 alpha) are faster than Biome (2-3x)
- Decision: Keep Biome for now due to maturity and CST-based editor support
- Reconsider when oxfmt reaches stable release

### Alternatives Considered

1. **Bun native test runner**
   - Pro: 5x faster than Vitest, zero dependencies
   - Con: Test isolation issues, limited tooling

2. **Jest**
   - Pro: Most popular, huge ecosystem
   - Con: 8-20x slower than alternatives, outdated architecture

### Consequences

**Positive**:

- Reliable TDD workflow with isolated tests
- Excellent watch mode for red-green-refactor cycle
- Coverage reports integrated with CI
- Consistent with Vite build tooling
- Strong TypeScript/React support

**Negative**:

- 3 additional dependencies vs Bun native
- Slightly slower than Bun (though fast enough in practice)

**Migration Path**:

- If Bun test fixes isolation issues in future, migration is easy (Jest-compatible API)

### Implementation Details

**Dependencies**:

```bash
bun add -d vitest @testing-library/react @testing-library/dom happy-dom
```

**Coverage Targets**:

- Minimum: 70% line coverage
- Target: 80%+ overall
- Critical paths (daemon keyboard logic): 90%+

**TDD Enforcement**:

- Documented in conventions.md
- Required for all new features/bug fixes
- CI runs tests on every commit
- Watch mode recommended for development

### Reconsider When

- Bun test implements proper test isolation
- Project scales beyond 10,000+ tests (speed becomes critical)
- Vitest maintenance stalls

---

## ADR-011

### Externalize configuration to JSON file

**Date**: 2025-12-30
**Status**: Accepted
**Decision Makers**: Project team

### Context

Application settings (theme, clipboard limit) were hardcoded in source files.
Users need to customize settings without recompiling.

### Decision

Use `~/.config/uti/config.json` for persistent user configuration with:

- `theme.color`: "midnight", "dark", or "light"
- `theme.size`: "minimal", "normal", or "wide"
- `clipboardHistoryLimit`: Number of items to store

### Rationale

**Separation of concerns**:

- Code defines behavior
- Config defines preferences
- Clear boundary between application logic and user settings

**Linux standards**:

- Follow XDG Base Directory spec (`~/.config/`)
- JSON format for human readability
- Auto-created with defaults on first run

**Auto-migration**:

- `clipboard.json` max_items syncs with `clipboardHistoryLimit` on startup
- No manual intervention required for existing users

### Alternatives Considered

1. **Environment variables**
   - Pro: Simple
   - Con: Not persistent, hard to edit

2. **TOML/YAML format**
   - Pro: More human-friendly
   - Con: Requires additional parser, JSON is standard

3. **Single combined file**
   - Pro: One file for everything
   - Con: Mixing config and data (clipboard history)

### Consequences

**Positive**:

- Users can customize settings without code changes
- Clear separation: `config.json` (settings) vs `clipboard.json` (data)
- Auto-migration ensures smooth upgrades

**Negative**:

- Two JSON files instead of one
- Potential for config/data desync (mitigated by auto-migration)

**Reconsider when**:

- Need for more complex config (nested settings, profiles)
- Performance issues with JSON parsing (unlikely at this scale)

---

## ADR-012

### Centralize theme management with Tailwind CSS v4 @theme

**Date**: 2025-12-30
**Status**: Accepted (Updated 2026-01-04)
**Decision Makers**: Project team

### Context

Color definitions were scattered across 6 locations (components, CSS files).
Tailwind CSS v4 introduced CSS-first configuration with `@theme` directive.

### Decision

Use Tailwind v4 `@theme` directive with CSS variables in `index.css`:

**Color themes** (3 options):

| Name     | Description        | Base Color          |
| -------- | ------------------ | ------------------- |
| Midnight | Slate-based dark   | slate-900 (#0f172a) |
| Dark     | Adwaita-inspired   | neutral (#1c1c1c)   |
| Light    | Default light      | white (#ffffff)     |

**Size themes** (3 options):

| Name    | Window | Font  | Padding |
| ------- | ------ | ----- | ------- |
| Minimal | 250px  | 12px  | 4px     |
| Normal  | 500px  | 14px  | 8px     |
| Wide    | 750px  | 16px  | 12px    |

```css
@theme {
  --color-app-bg: #ffffff;
  --size-font-base: 0.75rem;
}

.theme-dark {
  --color-app-bg: #1c1c1c;
}

.size-normal {
  --size-font-base: 0.875rem;
}
```

Components use semantic tokens: `bg-app-bg`, `text-app-text`

### Rationale

**Centralization**:

- All colors in one file (`index.css`)
- Single source of truth for theme
- Easy to modify entire color scheme

**Tailwind v4 best practices**:

- CSS-first approach (vs v3's JavaScript config)
- Leverages native CSS custom properties
- Better build-time performance

**Semantic naming**:

- `bg-app-bg` vs `bg-slate-900` (implementation detail)
- Easier to understand component intent
- Can change underlying colors without touching components

**Separate color and size**:

- Users can mix any color with any size
- 9 combinations possible (3 colors × 3 sizes)

### Alternatives Considered

1. **Tailwind v3 style (tailwind.config.js)**
   - Pro: Familiar to v3 users
   - Con: Not the v4 recommended approach

2. **Inline CSS variables in components**
   - Pro: Co-located with usage
   - Con: Duplicated definitions, hard to maintain

3. **CSS modules**
   - Pro: Scoped styles
   - Con: More complex, doesn't leverage Tailwind utilities

### Consequences

**Positive**:

- Theme changes in one file
- Follows Tailwind v4 conventions
- Color/size themes via class toggle (`.theme-{color}`, `.size-{size}`)
- Flexible combinations for user preference

**Negative**:

- VSCode CSS language server doesn't recognize `@theme` (shows warnings)
- Requires Tailwind v4 (beta), not stable yet

**Reconsider when**:

- Tailwind v5 changes `@theme` directive significantly
- Need for component-specific color overrides

---

## ADR-013

### Class-based dark mode only (no system theme detection)

**Date**: 2025-12-30
**Status**: Accepted
**Decision Makers**: Project team

### Context

Attempted to detect system theme via `prefers-color-scheme` media query.
WebKitGTK + Wayland doesn't properly report system color scheme.

### Decision

Use explicit class-based dark mode controlled by `config.json`:

- `@custom-variant dark (&:where(.dark, .dark *))`
- Theme set by `theme` config option
- No automatic system detection

### Rationale

**Technical limitation**:

- WebKitGTK on Wayland doesn't expose `prefers-color-scheme`
- Tested with standalone HTML - same issue
- X11 may work, but Wayland is primary target (Fedora 43 GNOME)

**User control**:

- Explicit config is predictable
- No "magic" behavior that might fail
- Users can set theme independently of system

**Implementation simplicity**:

- Class-based switching is reliable
- No need for media query listeners
- Works on all platforms

### Alternatives Considered

1. **Media query with fallback**
   - Pro: Respects system settings when available
   - Con: Unreliable on target platform

2. **Tauri API for system theme**
   - Pro: Platform-specific detection
   - Con: Tauri 2.x doesn't expose this API

3. **Manual theme toggle button**
   - Pro: User control
   - Con: Extra UI complexity for MVP

### Consequences

**Positive**:

- Reliable on all platforms
- Clear user control
- Simple implementation

**Negative**:

- No automatic sync with system theme
- Users must manually set preference

**Reconsider when**:

- WebKitGTK fixes `prefers-color-scheme` on Wayland
- Tauri adds system theme detection API
- Significant user demand for auto-detection

---

## ADR-014

### System tray implementation with AppIndicator

**Date**: 2025-12-30
**Status**: Accepted
**Decision Makers**: Project team

### Context

Application needed a way for users to control window visibility beyond
double Ctrl press. System tray is standard for background applications.

### Decision

Implement system tray using Tauri 2 `tray-icon` feature with libappindicator
backend for Linux.

### Rationale

**User Experience**:

- Tray icon provides visual indicator that app is running
- Context menu offers familiar interaction pattern
- Left-click toggle is intuitive for quick access

**Technical**:

- Tauri 2 has built-in tray support (no additional dependencies)
- libappindicator is standard on GNOME/Linux
- Reuses existing app icon (no new assets needed)

**Menu Design**:

- Show/Hide: Primary action for window toggle
- Auto-start: Toggle to enable/disable launch on login
- GitHub: Opens repository in browser (external link indicator `↗`)
- Version: Displays app version (disabled, info only)
- Quit: Essential for closing app from tray

### Alternatives Considered

1. **No tray icon**
   - Pro: Simpler implementation
   - Con: Users can't easily tell if app is running

2. **D-Bus only control**
   - Pro: No GUI dependencies
   - Con: Poor user experience, no visual feedback

### Consequences

**Positive**:

- Users can control app from tray
- Standard desktop application behavior
- Works on KDE, XFCE out-of-the-box

**Negative**:

- GNOME 43+ requires AppIndicator extension installation
- Adds setup complexity for GNOME users

**Documentation Added**:

- README: Installation instructions for AppIndicator
- README: Troubleshooting for GTK warnings
- context.md: System tray section with requirements

**Reconsider when**:

- GNOME restores native tray support

---

## ADR-015

### Separate RPM packaging from development workflow

**Date**: 2025-12-31
**Status**: Accepted
**Decision Makers**: Project team

### Context

Added `daemon:rpm` script for local RPM package building. Question arose whether
to include it in `daemon:all` for consistency with other `:all` scripts.

### Decision

Keep `daemon:rpm` separate from `daemon:all`. RPM packaging is a release task,
not a development task.

### Script Structure

```text
daemon:format  ─┐
daemon:lint    ─┼─→ daemon:all (development cycle)
daemon:build   ─┤
daemon:test    ─┘

daemon:rpm     ─────→ standalone (release packaging)
```

### Rationale

**Environment dependency**:

- `rpmbuild` is not universally available
- Including in `:all` would fail on macOS, Windows, or Linux without rpm-build
- Development workflow should work everywhere

**Separation of concerns**:

- `:build` = compile source to binary
- `:rpm` = package binary for distribution
- These are distinct lifecycle phases

**CI/CD alignment**:

- GitHub Actions release workflow calls `daemon:rpm` explicitly
- `ci:local` focuses on validation, not packaging
- Packaging happens only during release

**Consistency with Tauri**:

- `tauri:build` produces RPM as side effect (Tauri's design, not ours)
- Daemon follows explicit separation: build binary, then optionally package

### Alternatives Considered

1. **Include in daemon:all**
   - Pro: Consistent naming (`all` means everything)
   - Con: Breaks on systems without rpmbuild

2. **Add daemon:all:full including rpm**
   - Pro: Choice between quick and full
   - Con: Adds complexity, rarely needed

3. **Make rpmbuild optional in daemon:rpm**
   - Pro: Script never fails
   - Con: Silent failure is confusing

### Consequences

**Positive**:

- Development workflow works on any platform
- Clear separation: development vs release
- Explicit `bun run daemon:rpm` when packaging needed

**Negative**:

- `daemon:all` doesn't literally run "all" daemon tasks
- Developers must remember to test RPM before release

**Reconsider when**:

- Need for cross-platform packaging (AppImage, Flatpak)
- Automated nightly builds require packaging

---

## ADR-016

### Custom GNOME extension for tray and positioning

**Date**: 2026-01-01
**Status**: Superseded by ADR-031 (2026-11)
**Decision Makers**: Project team

### Context

On GNOME/Wayland, two features required privileged shell access:

1. **Tray icon**: GNOME 43+ removed native tray support
2. **Window positioning**: Wayland apps cannot query cursor position

### Decision

Create "uti for GNOME" extension that provides:

1. **StatusNotifierHost**: Displays Tauri's SNI tray icon in GNOME panel
2. **Cursor positioning**: Moves window to cursor on D-Bus signal

### Rationale

**Single dependency**:

- One extension handles both tray and positioning
- No need for third-party AppIndicator extension
- Full control over behavior

**Architecture fit**:

- Extension listens to same D-Bus signal as Tauri app
- D-Bus broadcast enables parallel handling
- Extension uses `Meta.Window.move_frame()` for positioning

### Alternatives Considered

1. **AppIndicator extension + libappindicator**
   - Pro: More widely used
   - Con: Doesn't solve positioning issue

2. **Separate extensions for tray and positioning**
   - Pro: Modular
   - Con: More complexity for users

### Consequences

**Positive**:

- Single installation for full GNOME support
- Custom tray menu matches app exactly
- Cursor positioning works on Wayland

**Negative**:

- Must maintain GNOME extension separately
- Extension API changes with GNOME versions

---

## ADR-017

### Unified component naming (uti-daemon)

**Date**: 2026-01-01
**Status**: Accepted
**Decision Makers**: Project team

### Context

Keyboard daemon was named `double-ctrl` in early development, which didn't match the project branding.

### Decision

Rename daemon to `uti-daemon` for consistency with `uti` (Tauri app) and `uti for GNOME` (extension).

### Changes

| Before | After |
| ------ | ----- |
| `double-ctrl.service` | `uti-daemon.service` |
| `double-ctrl.spec` | `uti-daemon.spec` |
| Binary: `double-ctrl` | Binary: `uti-daemon` |

### Rationale

- Unified branding across all components
- Clear association: `uti-daemon` serves `uti` app
- Easier to discover related packages

### Consequences

**Positive**:

- Consistent naming
- Better discoverability

**Negative**:

- Breaking change for existing installations (requires reinstall)

---

## ADR-018

### Daemon lifecycle bound to graphical session

**Date**: 2026-01-01
**Status**: Accepted
**Decision Makers**: Project team

### Context

After user re-login, double Ctrl press stopped working. The daemon was holding
a stale D-Bus session connection from the previous login session.

### Decision

Bind daemon lifecycle to `graphical-session.target`:

- `BindsTo=graphical-session.target`: Stop daemon when session ends
- `WantedBy=graphical-session.target`: Start daemon when session starts
- Handle D-Bus errors gracefully without exiting monitor loop

### Rationale

**Session-aware design**:

- D-Bus session bus is per-login session
- Daemon must restart with fresh connection after re-login
- `BindsTo` ensures clean shutdown on logout

**Graceful error handling**:

- D-Bus send errors during logout shouldn't crash the daemon
- Log errors but continue monitoring keyboards

### Consequences

**Positive**:

- Double Ctrl works reliably after re-login
- Clean daemon lifecycle management
- No stale connections

**Negative**:

- Requires `systemctl --user disable && enable` when changing `WantedBy`

---

## ADR-019

### Launcher feature with system history integration

**Date**: 2026-01-02
**Status**: Accepted
**Decision Makers**: Project team

### Context

Users wanted quick access to frequently used applications beyond clipboard history.
Need to launch apps with their recent files (jump lists) like Windows taskbar.

### Decision

Add launcher tab with:

1. **JSON configuration** (`~/.config/uti/launcher.json`) for command definitions
2. **System history integration** via recently-used.xbel (freedesktop standard)
3. **VSCode support** via SQLite database parsing

### Rationale

**System API approach**:

- Uses existing freedesktop standard (no custom tracking needed)
- Works with any GTK app that writes to recently-used.xbel
- No file watching or daemon required

**JSON configuration**:

- Simple, human-readable format
- Consistent with existing config.json
- Flexible history source per command

**Tab-based UI**:

- Preserves existing clipboard functionality
- Clear separation between features
- Keyboard navigation (←/→ for tabs, ↑/↓ for items)

### Alternatives Considered

1. **Custom file tracking daemon**
   - Pro: Works with any app
   - Con: Complex, resource-intensive

2. **Desktop file parsing (.desktop)**
   - Pro: Standard app definitions
   - Con: Doesn't provide recent files

3. **Bookmark-based approach**
   - Pro: User curated
   - Con: No automatic recent files

### Consequences

**Positive**:

- Quick app launching with recent files
- Works with existing GTK ecosystem
- No additional daemons or services

**Negative**:

- Limited to apps that write to recently-used.xbel
- VSCode requires custom SQLite parsing
- History accuracy depends on app behavior

**Reconsider when**:

- Need to support non-GTK apps (KDE, Electron)
- recently-used.xbel format changes significantly

---

## ADR-020

### markdownlint configuration rationale

**Date**: 2026-01-03
**Status**: Accepted
**Decision Makers**: Project team

### Context

Document the rationale for each rule in `.markdownlint.json`.

### Configuration and Rationale

| Rule  | Setting                   | Reason                                        |
| ----- | ------------------------- | --------------------------------------------- |
| MD013 | `false`                   | Line breaks reduce readability; editors wrap  |
| MD024 | `siblings_only: true`     | ADR template repeats same headings            |
| MD033 | `allowed_elements: [...]` | README needs HTML for styling                 |
| MD041 | `false`                   | README starts with div (badges)               |

---

## ADR-021

### Adopt develop branch workflow (Git-flow simplified)

**Date**: 2026-01-03
**Status**: Superseded by ADR-029
**Decision Makers**: Project team

### Context

Features merged to main immediately updated README, but releases happened later.
This caused README to describe features not yet available in the latest release.

### Decision

Adopt a simplified Git-flow with:

- `main`: Stable releases only
- `develop`: Latest development
- `claude/*`: Feature branches (PR to develop)
- `release/vX.Y.Z`: Release preparation (PR to main)

### Rationale

**Separation of concerns**:

- README on main matches latest release
- Users downloading release get accurate documentation
- Developers can preview upcoming features on develop

**Minimal workflow change**:

- Only PR target changes (develop instead of main)
- Release workflow already handles version bumping
- Auto-sync after release keeps develop up-to-date

### Alternatives Considered

1. **Separate docs branch**
   - Pro: Minimal change
   - Con: Complex, docs can desync from code

2. **Version-specific READMEs**
   - Pro: Detailed per-version docs
   - Con: Maintenance burden

3. **Release notes only (no README changes)**
   - Pro: Simple
   - Con: README becomes stale

### Consequences

**Positive**:

- README always matches latest release
- Clear separation: develop = latest, main = stable
- Existing workflow mostly unchanged

**Negative**:

- One extra branch to maintain
- Must remember to PR to develop, not main
- Sync workflow adds complexity

**Reconsider when**:

- Team size grows (may need more branches)
- Release frequency changes significantly

---

## ADR-022

### PR-based sync-develop workflow

**Date**: 2026-01-03
**Status**: Superseded by ADR-029
**Decision Makers**: Project team

### Context

sync-develop.yml failed during v0.0.10 release because develop branch has
protection rules requiring CI checks. Direct push was rejected.

### Decision

Change sync-develop.yml to create a PR instead of pushing directly:

1. Create sync branch from main
2. Create PR to develop with auto-merge enabled
3. PR goes through normal CI and merges automatically

### Rationale

**Branch protection compatibility**:

- PRs go through required CI checks
- Auto-merge handles the merge after CI passes
- No need to bypass protection rules

**Consistency**:

- All changes to develop go through PRs
- Audit trail for sync operations

### Consequences

**Positive**:

- Works with branch protection rules
- CI validates sync changes
- Clear PR history

**Negative**:

- Slightly more complex workflow
- Creates additional sync branches (cleaned up by --delete-branch)

---

## ADR-023

### Window pinning with GNOME extension for always-on-top

**Date**: 2026-01-04
**Status**: Superseded by ADR-031 (2026-11)
**Decision Makers**: Project team

### Context

Window pinning feature requested to keep window visible during frequent
clipboard access. On Wayland/GNOME, `set_always_on_top()` is ignored by Mutter.

### Decision

Two-phase implementation:

1. **Phase 1.5**: Pin state disables auto-hide and ignores double Ctrl toggle
2. **Phase 2**: D-Bus signal `SetAlwaysOnTop(bool)` to GNOME extension, which
   calls `Meta.Window.make_above()`

### Rationale

**Wayland security model**:

- Mutter ignores app-level always-on-top requests
- Only compositor (GNOME Shell) can control window stacking
- Extension is the only way to access `Meta.Window.make_above()`

**Leveraging existing infrastructure**:

- GNOME extension already exists for tray and positioning
- D-Bus signal pattern already established
- No new dependencies

### Alternatives Considered

1. **GTK always-on-top APIs**
   - Pro: No extension needed
   - Con: Doesn't work on Wayland/Mutter

2. **org.gnome.Shell.Eval D-Bus**
   - Pro: No extension changes
   - Con: Disabled for security (GNOME 3.38+)

3. **Pin = auto-hide disable only**
   - Pro: Simpler, works everywhere
   - Con: Window can be covered by other windows

### Consequences

**Positive**:

- Full pinning functionality on GNOME/Wayland
- Consistent with existing architecture
- Graceful degradation (auto-hide still works without extension)

**Negative**:

- GNOME-specific (KDE/Sway need separate implementation)
- Requires extension reload after update

**Reconsider when**:

- Wayland standardizes always-on-top protocol
- KDE/Sway support needed

---

## ADR-024

### Snippets feature with delayed pin mechanism

**Date**: 2026-01-05
**Status**: Accepted
**Decision Makers**: Project team

### Context

Users requested ability to save frequently used clipboard items permanently.
The feature should integrate with existing tab-based UI and clipboard workflow.

### Decision

Add Snippets tab with delayed pin mechanism:

1. **Tab placement**: Clipboard → Snippets → Launcher
2. **Storage**: `~/.config/uti/snippets.json` with UUID-based IDs
3. **Pin mechanism**: Delayed move (mark in clipboard → move on window close)
4. **UI**: Same list/search pattern as Clipboard and Launcher

### Rationale

**Delayed pin vs immediate move**:

- Immediate move breaks user flow (item disappears mid-work)
- Delayed move allows accumulating multiple pins before processing
- Visual feedback (pin icon) confirms user intent
- Consistent with "work session" mental model

**Separate storage file**:

- Snippets are user-curated, persist across clipboard clears
- Different lifecycle than transient clipboard history
- Easier backup/migration of permanent items

**Tab ordering**:

- Clipboard is primary use case (default tab)
- Snippets are clipboard-related (placed next to clipboard)
- Launcher is distinct feature (rightmost)

### Alternatives Considered

1. **Immediate move on pin click**
   - Pro: Simpler implementation
   - Con: Disruptive UX, item disappears immediately

2. **Star/favorite within clipboard**
   - Pro: Single list, simpler UI
   - Con: Mixes transient and permanent items, confusing

3. **Context menu for pin**
   - Pro: Cleaner item UI
   - Con: Hidden functionality, extra click required

### Consequences

**Positive**:

- Non-disruptive pin workflow
- Clear separation of transient vs permanent items
- Consistent UI pattern across all tabs
- Keyboard navigation works uniformly

**Negative**:

- Delayed move may confuse users expecting immediate action
- Pin state is lost if app crashes before window close
- Index-based removal requires descending order processing

**Reconsider when**:

- Users request immediate move option
- Need for snippet categories/folders
- Sync across devices requested

---

## ADR-025

### ENODEV handling for sleep/resume recovery

**Date**: 2026-01-06
**Status**: Updated (2026-01-11)
**Decision Makers**: Project team

### Context

After system sleep/resume, the daemon continues running but fails to receive
keyboard events. The kernel reinitializes USB devices during resume, which
invalidates the evdev file descriptors held by the daemon. The daemon enters
an infinite error loop logging `No such device (os error 19)` without recovery.

Related: ADR-018 solved a similar issue for re-login (stale D-Bus connection)
using `BindsTo=graphical-session.target`. However, sleep/resume does not
terminate the graphical session, so the daemon is not restarted.

### Decision

Use evdev's async EventStream API to enable proper task cancellation:

1. Change `evdev` dependency to include `tokio` feature
2. Replace `device.fetch_events()` with `stream.next_event().await`
3. ENODEV detection logic remains the same (`e.raw_os_error() == Some(19)`)
4. `RestartSec=1s` in systemd service for restart backoff

### Decision History

**Phase 1 (2026-01-06)**: Detect ENODEV and return error from monitor task.

- Issue: `Vec<JoinHandle>` waited for all tasks, process never exited.

**Phase 2 (2026-01-10, uti-dev#51)**: Change to `JoinSet` + `join_next()`.

- Issue: `fetch_events()` is synchronous blocking, `abort()` has no effect.

**Phase 3 (2026-01-11, uti-dev#56)**: Use EventStream (async API).

- `next_event().await` provides cancellation point for `abort()`.
- All tasks now properly cancel when any device disconnects.

### Rationale

**Why EventStream over fetch_events**:

- `fetch_events()` is synchronous blocking - no `.await` point
- `JoinSet::abort_all()` only takes effect at `.await` points
- Internal keyboards may continue working after USB device ENODEV
- Process never exits if any device keeps blocking

**EventStream benefits**:

- `next_event().await` provides cancellation point
- When any device returns ENODEV, `join_next()` completes
- `JoinSet` drop triggers `abort_all()` on remaining tasks
- All tasks cancel at their next `.await`
- Process exits cleanly, systemd restarts with fresh state

### Alternatives Considered

1. **Retry with exponential backoff**
   - Pro: No daemon restart
   - Con: Never recovers if device path changes

2. **inotify/udev device monitoring**
   - Pro: Handles any hotplug event
   - Con: High complexity, overkill for sleep/resume

3. **Bind to sleep.target**
   - Pro: Explicit sleep handling
   - Con: Doesn't cover USB disconnect scenarios

4. **std::process::exit(1)**
   - Pro: Guaranteed process termination
   - Con: Skips cleanup, not idiomatic Rust

### Consequences

**Positive**:

- Automatic recovery after sleep/resume
- No log spam on device disconnect
- Works for any ENODEV scenario (sleep, USB unplug)
- Proper async cancellation (idiomatic tokio)

**Negative**:

- Brief interruption during daemon restart (~1s)
- All keyboards reconnect together
- Requires evdev `tokio` feature (additional compile-time dependency)

**Reconsider when**:

- Need sub-second recovery time
- Need per-device reconnection without full restart

---

## ADR-026

### Prompt feature with uinput auto-paste

**Date**: 2026-01-10
**Status**: Accepted
**Decision Makers**: Project team

### Context

Users wanted a quick way to input text and paste it to the active window.
On Wayland, applications cannot directly inject keystrokes or access other
windows, requiring a system-level solution.

### Decision

Add Prompt tab with auto-paste functionality:

1. **Frontend**: New Prompt tab with textarea and Ctrl+Enter submit
2. **Window mode**: Horizontal layout (700x300) for Prompt tab
3. **Auto-paste**: D-Bus TypeText signal triggers daemon to simulate Ctrl+Shift+V via uinput
4. **Permissions**: udev rule grants input group access to /dev/uinput

### Rationale

**uinput approach**:

- Works on all Wayland compositors (GNOME, KDE, Sway)
- Uses same input group as keyboard monitoring
- Ctrl+Shift+V simulation avoids keyboard layout issues

**Architecture alignment**:

- Leverages existing daemon infrastructure
- D-Bus signal pattern consistent with DoubleTap/SetAlwaysOnTop
- No new dependencies (evdev already supports uinput)

**Why Ctrl+Shift+V**:

- Ctrl+V doesn't work in terminal emulators (reserved for interrupt)
- Ctrl+Shift+V works in both terminals and most GUI apps
- Trade-off: Some text editors may require manual Ctrl+V paste

### Alternatives Considered

1. **ydotool**
   - Pro: Full keyboard simulation
   - Con: Requires separate daemon, additional dependency

2. **GNOME extension Clutter VirtualDevice**
   - Pro: Native GNOME integration
   - Con: GNOME-only, doesn't work on other desktops

3. **wtype**
   - Pro: Wayland-native
   - Con: Only works on wlroots-based compositors, not GNOME

### Consequences

**Positive**:

- Desktop-environment independent solution
- Reuses existing input group permissions
- Consistent with existing architecture

**Negative**:

- Requires udev rule for /dev/uinput access
- Small delay (100ms) needed for focus to return to previous window
- Ctrl+Shift+V may not work in some GUI text editors (user must paste manually)

**Reconsider when**:

- Wayland standardizes input injection API
- Need for character-by-character typing (shortcuts, mouse clicks)

---

## ADR-027

### Settings UI with declarative schema and i18n

**Date**: 2026-01-11
**Status**: Superseded by ADR-030 (2026-11)
**Decision Makers**: Project team

### Context

Users needed a way to configure application settings (theme, clipboard limit,
language) without editing JSON files directly. The UI should be extensible
for future settings and support multiple languages.

### Decision

Implement a settings window with:

1. **Declarative schema** (`settings/schema.ts`) for automatic UI generation
2. **react-i18next** for settings-only internationalization (en/ja)
3. **Separate window** opened from tray menu
4. **Rust module refactoring** (config/, tray/, settings/)

### Schema Design

```typescript
{
  id: 'appearance',
  titleKey: 'sections.appearance',
  fields: [
    {
      key: 'themeColor',
      labelKey: 'fields.themeColor.label',
      type: 'select',
      configPath: 'theme.color',
      options: [...]
    }
  ]
}
```

Adding a new setting requires only:

1. Add field to schema
2. Add translation keys
3. Update Rust config struct

### Rationale

**Declarative over imperative**:

- Single source of truth for settings structure
- Automatic form generation reduces boilerplate
- Easy to add/remove settings without touching components

**Settings-only i18n**:

- Main UI is simple (tab names, status), doesn't need i18n
- Settings has more complex labels and descriptions
- Keeps main bundle size small

**Separate window**:

- Settings context differs from main window
- Can have different window size/style
- Independent lifecycle (persist while main hides)

**Rust module refactoring**:

- main.rs reduced from 1120 to ~480 lines
- Clear separation: config/, tray/, settings/
- Easier to test individual modules

### Alternatives Considered

1. **Hardcoded settings form**
   - Pro: Simpler initial implementation
   - Con: Tedious to add new settings

2. **JSON schema with react-hook-form**
   - Pro: More flexible validation
   - Con: Overkill for simple settings

3. **Full app i18n (main + settings)**
   - Pro: Consistent localization
   - Con: Unnecessary for minimal main UI

### Consequences

**Positive**:

- Easy to add new settings
- Bilingual settings (en/ja)
- Cleaner Rust code organization
- Schema-driven validation

**Negative**:

- Schema adds abstraction layer
- i18n adds bundle size to settings only
- Separate window is different from main UI flow

**Reconsider when**:

- Main UI needs i18n support
- Settings become complex enough for tabs/navigation
- Need for settings sync across devices

---

## ADR-028

### Scalable project memory with ADR archiving

**Date**: 2026-01-11
**Status**: Superseded (2026-11-15): all ADRs live in `docs/adr/` and are not auto-loaded
**Decision Makers**: Project team

### Context

`.claude/rules/` files are automatically loaded at the start of every Claude Code
session. With 27 ADRs (1,724 lines in `decisions.md`), context window usage was
becoming a concern. Most ADRs document completed decisions that rarely need
reference during development.

### Decision

Archive finalized ADRs to `.claude/archive/adr-archive.md`:

1. **Archive location**: `.claude/archive/` (outside `.claude/rules/`, not auto-loaded)
2. **Active ADRs**: Keep only frequently-referenced decisions in `decisions.md`
3. **Criteria for active**: GNOME extension, daemon lifecycle, workflow, recent changes
4. **Reference pattern**: Link to archive from `decisions.md` header

### Active ADRs (4)

| ADR | Topic | Reason |
| --- | ----- | ------ |
| 016 | GNOME extension | Extension development reference |
| 018 | Daemon lifecycle | systemd configuration reference |
| 023 | Window pinning | GNOME extension feature |
| 027 | Settings UI | Latest feature |

### Archived ADRs (23)

001-015, 017, 019-022, 024-026 - All finalized decisions with stable implementations.

### Rationale

**Context efficiency**:

- Reduces auto-loaded content by ~1,300 lines (54%)
- Preserves decision history without consuming session context
- Archive accessible when needed via explicit read

**Clear separation**:

- Active: Decisions that inform current development
- Archived: Historical record of completed decisions

### Alternatives Considered

1. **Delete old ADRs**
   - Pro: Maximum reduction
   - Con: Loses valuable decision history

2. **GitHub Wiki**
   - Pro: Completely external
   - Con: Harder to reference, version control separate

3. **Summarize ADRs**
   - Pro: Keeps essence, reduces size
   - Con: Loses detailed rationale

### Consequences

**Positive**:

- 54% reduction in auto-loaded rules content
- Decision history preserved and accessible
- Clear guideline for future ADR archiving

**Negative**:

- Must manually read archive when referencing old decisions
- Two files to maintain instead of one

**Reconsider when**:

- Archive grows beyond 50 ADRs (consider further organization)
- Claude Code supports selective rule loading

---

## ADR-029

### D-Bus connection retry for Tauri app

**Date**: 2026-01-12
**Status**: Accepted
**Decision Makers**: Project team

### Context

After login or system startup, the Tauri app may start before the uti-daemon.
When this happens, `DoubleTapProxy::new()` fails because the daemon hasn't
registered its D-Bus bus name yet. The original implementation returned an
error immediately without retry, leaving the app unable to receive double
Ctrl signals until manually restarted.

This is the counterpart to ADR-025 (daemon-side sleep/resume recovery).

### Decision

Add exponential backoff retry loop to `listen_dbus()` function:

1. Retry D-Bus session connection, proxy creation, and signal stream acquisition
2. Use exponential backoff: 1s → 2s → 4s → ... → max 30s
3. Reset backoff to 1s on successful signal stream acquisition
4. Automatically reconnect when stream ends (daemon restart)

### Rationale

**Exponential backoff over fixed interval**:

- Reduces log spam when daemon is unavailable for extended periods
- Quick recovery (1s) when daemon starts shortly after app
- Caps at 30s to balance responsiveness and resource usage

**Infinite retry over max attempts**:

- App should always be ready to receive signals
- Daemon may start at any time (user intervention, systemd restart)
- Matches daemon's "always running" design philosophy

**No Result return type**:

- Function never "fails" in a recoverable way
- Caller doesn't need to handle errors
- Simplifies spawn site

### Alternatives Considered

1. **Retry with max attempts, then fail**
   - Pro: Bounded behavior
   - Con: App becomes non-functional after max attempts

2. **Fixed 1s interval**
   - Pro: Simpler implementation
   - Con: Log spam if daemon unavailable

3. **systemd dependency ordering**
   - Pro: Guarantees startup order
   - Con: App not managed by systemd (autostart via .desktop)

### Consequences

**Positive**:

- App works regardless of startup order
- Automatic recovery from daemon restarts
- Reduced log spam with exponential backoff

**Negative**:

- Up to 30s delay if daemon starts much later
- Slightly more complex code than original

**Reconsider when**:

- Need guaranteed sub-second recovery
- App becomes systemd-managed (can use After= dependency)

---

## ADR-030

### Native GTK4 UI with libadwaita

**Date**: 2026-11-14
**Status**: Accepted (supersedes ADR-027; shipped in v0.3.0)
**Decision Makers**: Project team

### Context

uti targets GNOME/Wayland only. Tauri + React added a webview, a JS toolchain
and IPC surface (arbitrary command execution, `csp: null`), while the hard
platform problems (positioning, always-on-top, clipboard monitoring, double
modifier tap) are solved outside the UI framework anyway.

### Decision

gtk4-rs (`gnome_50`) + libadwaita (`v1_9`), no Relm4, for the popup and the
settings window. UI logic lives in pure `app/src/state/` modules; widgets only
apply state. Colors follow the system; `theme.size` remains as density.

### Alternatives Considered

1. GPUI: no window hide/activate on Linux, unofficial crate snapshots.
2. Slint: cross-platform with tray, but non-native look and licensing review.
3. Relm4: adds a 0.x dependency and tokio; the `state/` split already gives
   testable updates.
4. Keep Tauri: cross-platform not needed; webview attack surface.

### Consequences

**Positive**: one language for app and daemon, native look (dark mode, accent,
IME, HiDPI), no JS toolchain.

**Negative**: GNOME-only; custom color themes dropped; widgets are not
unit-tested.

**Reconsider when**: Windows/macOS/KDE support becomes a concrete goal
(re-evaluate Slint).

---

## ADR-031

### App owns state; extension and daemon are D-Bus services

**Date**: 2026-11-14
**Status**: Accepted (supersedes ADR-016, ADR-023)
**Decision Makers**: Project team

### Context

The app, daemon and extension reacted to the same broadcast signals, which
raced (positioning before the window existed, sleeps as coordination). The
extension also hosted a StatusNotifierWatcher for Tauri's tray icon.

### Decision

- The app is the single owner of state and calls the others.
- Daemon (`io.github.noppomario.uti.Daemon`, `Daemon1`): only signal
  `Triggered` on double Ctrl.
- Extension (`io.github.noppomario.uti.Shell`, `Shell1`): methods
  `PositionAtPointer`, `SetAbove`, `Paste`, signal `ClipboardChanged`
  (`Meta.Selection` watch). Its own panel menu calls the app's GActions.
- App: `GApplication` owns `io.github.noppomario.uti`; actions `toggle`,
  `show`, `hide`, `settings`, `check-updates`, `quit`.
- Interfaces are versioned (`...1`); `Shell1` methods check that the caller
  owns the app name.

### Consequences

**Positive**: no signal races or sleeps; no SNI on GNOME; clipboard capture
without polling.

**Negative**: positioning, always-on-top and the panel menu require the
extension (pin falls back to "no auto-hide"); extension follows GNOME Shell
versions.

**Reconsider when**: Wayland gets standard positioning / always-on-top /
data-control protocols in Mutter.

---

## ADR-032

### Distribute via COPR from a single spec

**Date**: 2026-11-15
**Status**: Accepted (first release: v0.4.0)
**Decision Makers**: Project team

### Context

RPMs attached to GitHub Releases were installed by `install.sh` and an in-app
updater (downloads to `/tmp`, `pkexec`, no signature check). The extension was
unzipped into the user's home.

### Decision

- COPR `noppomario/uti` (SCM, `make_srpm`). `packaging/uti.spec` builds
  `uti`, `uti-daemon` and `gnome-shell-extension-uti` (system-wide) from a
  vendored tarball, offline and `--locked`, with Fedora's rust.
- `release.yml` triggers COPR via the `COPR_WEBHOOK_URL` webhook;
  `.copr/Makefile` builds the latest `vX.Y.Z` tag, never the branch tip.
  A tag ruleset blocks moving or deleting `v*` tags.
- GitHub Releases carry notes only. Updates: `dnf upgrade`. No updater.
- deb/Ubuntu only on request (Ubuntu lacks libadwaita 1.9).

### Alternatives Considered

1. Keep Release assets: unsigned, needs an updater.
2. `copr-cli` in CI: API token expires every 180 days.
3. Fedora official packages: package review and crate packaging overhead.

### Consequences

**Positive**: signed repo, standard updates, CI `RPM build` job checks the
spec on every packaging change.

**Negative**: Fedora-only; a leaked webhook can only rebuild the latest tag.

---

## ADR-033

### Tooling pinned in the repository (mise, just, lefthook)

**Date**: 2026-11-15
**Status**: Accepted
**Decision Makers**: Project team

### Context

After the rewrite only Rust remained, yet bun/npm still ran tasks, husky and
lint-staged. Lint tools were unpinned, so local results could differ from CI.

### Decision

- Rust via rustup, pinned by `rust-toolchain.toml` (Fedora 44's version).
- Other tools pinned in `mise.toml` + `mise.lock` (aqua backend, checksums);
  no node.
- `just` recipes are the only entry points; CI runs the same recipes, and
  `just ci` equals CI. Recipes fail when a tool is missing.
- lefthook: pre-commit formats staged files, commit-msg checks Conventional
  Commits, pre-push runs `just lint-rust test`.
- CI: SHA-pinned actions, least-privilege tokens, no PAT, jobs skipped by
  changed files, one required check (`Merge gate`). Dependabot monthly with a
  7-day cooldown, merged by hand. CodeQL off PRs.

### Consequences

**Positive**: reproducible local checks; no JS toolchain; faster PR CI.

**Negative**: contributors need mise and rustup; mise tools are updated by
hand (`mise outdated`).

---

## ADR-034

### Trunk-based development on main

**Date**: 2026-11-14
**Status**: Accepted (supersedes ADR-021, ADR-022)
**Decision Makers**: Project team

### Context

The `develop` / `main` split (ADR-021) added sync PRs after every release and
drifted when a change landed on `main` directly (#117). With a single
maintainer it gave no benefit: stable versions are already identified by tags.

### Decision

- `main` is the only long-lived branch. Work on short-lived `claude/*`
  branches and open PRs to `main`.
- The release skill opens `release/vX.Y.Z` from `main`; merging it makes
  `release.yml` tag the release (amended 2026-11-15, no PAT).
- Remove `develop`, `sync-develop.yml` and Dependabot `target-branch`.

### Consequences

**Positive**: no sync PRs, Dependabot config applies immediately, one diff base.

**Negative**: `main` may contain unreleased work; users install tagged
releases (COPR, ADR-032), not the branch.

---

## ADR-035

### Pointer input: each sensor reports what only it can see

**Date**: 2026-11-22
**Status**: Accepted
**Decision Makers**: Project team

### Context

Closing the popup on outside clicks (#225) and planned mouse launch gestures
need pointer input. PoCs on GNOME 51 (Fedora 45):

- The extension (Clutter event filter, stage `captured-event`, background
  actor) sees presses on the desktop background and Shell UI, and can stop
  them. Presses on Wayland client windows never reach it and cannot be stopped.
  Clutter 51 has no `get_click_count()`.
- The daemon (evdev) sees mouse buttons, double clicks and left-held + right
  presses, but not touchpad taps, two-finger taps or which clickpad area was
  pressed (libinput synthesizes those in the compositor).
- Grabbing the mouse (`EVIOCGRAB`) and re-emitting through uinput keeps speed,
  scrolling and normal right clicks intact, and stops the right press of a
  left-held + right gesture over any app.
- On the desktop, holding left opens GNOME's long-press background menu, which
  takes focus. Only the extension can stop that left press.

### Decision

- Clicks on app windows: focus loss (GTK `is-active`), as today.
- Clicks the extension can see (background, Shell UI): `Shell1.ShellPressed`,
  excluding its own panel button. Location facts come from the extension.
- Location-independent device gestures (double Ctrl, mouse double click,
  left-held + right): daemon. Suppressing the right press needs a mouse grab.
- All decisions (visible, pinned, ignore right after showing) are made in the
  app (`app/src/state/`). Daemon and extension never know app state.
- Planned launch features: desktop double click = daemon double click + app
  asks the extension whether the pointer is over the desktop; left-held + right
  = daemon with grab, plus the extension stopping the desktop left long-press
  menu only while that feature is enabled.

### Consequences

**Positive**: works for taps and any pointer device for outside clicks; no
re-implementation of libinput in the daemon; role split of ADR-031 kept.

**Negative**: two sensors for pointer input (by location); touchpad taps cannot
trigger daemon gestures; desktop double click with desktop-icons extensions
(DING) is untested (#226); left long-press background menu is lost while the gesture
feature is on.

## ADR-036

### Context menus in the popup: focus loss is ignored while a menu is open

**Date**: 2026-11-23
**Status**: Accepted
**Decision Makers**: Project team

### Context

Row context menus (`gtk::PopoverMenu`) are the first popovers in the popup and
the base for a later cascading launcher. Measured on GNOME 51 (Fedora 45):

- Opening the menu moves keyboard focus to its xdg_popup: the window's
  `is-active` turns false, which hid the unpinned popup (ADR-035: focus loss).
- A popover stays in the window's widget tree (parented to the stack), so the
  window-level capture key handler and the focus-follow handler see its keys
  and focus.
- While the menu's popup grab is on, presses on the menu reach the extension's
  stage filter and were reported as `Shell1.ShellPressed`, hiding the popup.

### Decision

- `WindowState` ignores focus loss while a menu is open. After it closes, the
  app checks `is-active` once; if focus went to another window, it hides as
  for any focus loss. Shell presses hide as before.
- While the menu is visible, the window's key and focus handlers do nothing.
- The extension does not report presses inside client window actors (app
  windows and their popups) as `ShellPressed`.

### Consequences

**Positive**: menus work unpinned; outside-click hiding is unchanged.

**Negative**: the post-close check is a short timeout (focus returns only
after the popup is gone); nested popovers must follow the same rules
(extended by ADR-037).

## ADR-037

### Launcher tree and cascading levels

**Date**: 2026-11-26
**Status**: Accepted
**Decision Makers**: Project team

### Context

The Launcher becomes an Orchis-style menu launcher: folders cascade sideways,
later with app categories, directories, power actions and drag-and-drop
editing. In Orchis, child levels are "child windows" that look like the
launcher itself and open on hover; registering by drag-and-drop needs the
launcher pinned. A first spike with plain GTK popovers (bubbles, every row a
branch, no hover rules) felt wrong; the agreed behavior comes from an
interactive mock.

### Decision

- `launcher.json` `items` is a tree of nodes typed by `type`: `folder`
  {name, children}, `command` {name, command, args, historySource},
  `separator`. Every node has an optional `id`, generated at load when
  missing. Later types are new `NodeKind` variants: `directory` {path},
  `file`, `url`, `recent`, `snippets`. Saving ids and unknown types: see
  ADR-038. Without `items`, the old `commands` array is
  read as `command` items; with neither, the default tree is `apps`,
  `separator` and one `power` node per action.
- Generated nodes (phase 2): `apps` lists installed apps (`should_show`)
  in one sub-level per freedesktop main category (an app's first one, else
  "Other"; GNOME's classic menu names, symbolic theme icons); the XDG menu
  files are not parsed. `app` {desktopId} is one installed app, left out
  when missing. `power`: Lock (`org.gnome.ScreenSaver`), Suspend (logind),
  Log Out / Restart / Power Off (`org.gnome.SessionManager`, which shows
  GNOME's confirmation). `apps` {category} is one category and `power`
  {action} one action; without them they are menus of all. Every visible
  row is one node, so it can be edited and dragged on its own: no node
  expands in place.
- An app row (from `apps` or `app`) has its recent files as children when
  `recently-used.xbel` records it under its desktop id, program or name.
- A `command` with `historySource` has its recent files as children; the
  side jump list is gone.
- Navigation is a content-agnostic stack of levels (`state/tree.rs`), so
  snippet groups can reuse it. Level 0 is the tab's list; deeper levels are
  `gtk::Popover`s to the right of the row (top edges aligned, flipped by
  GTK at screen edges), styled like the main list.
- Behavior: hovering a row selects it (one highlight for pointer and keys);
  a row with children opens after 300 ms, a click opens at once. Hovering
  another row closes the open child only after the same delay, so moving
  into the child keeps it (no menu-aim). Rows on the open path keep a
  neutral highlight. Keys: Up/Down in the active level (closing its
  children), Right opens, Left/Esc close one level, Enter launches or opens
  folders, 1-9 pick in the active level.
- Rows show a 16px icon instead of a number (1-9 still pick): folders and
  file types from the icon theme, commands the icon of the installed app
  running the same program (same arguments when several do), overridable
  with `icon`.
- Typing searches commands and `app` nodes of the whole tree and installed
  apps as one flat list; an app already in the tree is listed once (by
  desktop id), and tree items win over apps of the same name.
- Levels are popovers without `autohide`: no grab, so the main window keeps
  keyboard focus (keys go through the window's handler to `Nav`), clicks on
  the main list are not swallowed, and focus loss still hides the unpinned
  popup. Pinned, focus loss closes the open levels. `WindowState` counts
  focus-taking popovers (ADR-036 menus) instead of a flag, so one opened
  from inside a level works.
- Drag-and-drop (spike on GNOME 51): between nested non-grab popovers, drops
  arrive and no popover closes; the main window loses `is-active` during the
  drag. Drops from other apps: not confirmed yet; phase 4 adds it to the e2e
  checks (`tools/e2e`, headless GNOME Shell with RemoteDesktop input), which
  verify the hover, key and click behavior above. Power actions there only
  log their call (`UTI_DRY_POWER`).

### Consequences

**Positive**: one tree model and navigation for all later node types;
levels behave like classic cascading menus; no focus juggling for levels.

**Negative**: editing by drag-and-drop must ignore focus loss while a drag
is in progress; levels can only be checked by hand (hover timing).

## ADR-038

### Editing the launcher from the popup

**Date**: 2026-11-27
**Status**: Accepted; menus and the item editor changed by ADR-043, the ⋮ buttons by ADR-061, deleting by ADR-063
**Decision Makers**: Project team

### Context

Launcher items were edited only by hand in `launcher.json`. Orchis edits its
launcher on the launcher itself (right-click, later drag-and-drop), and uti
edits snippets from row menus with the editor in Settings. Until now uti
never wrote `launcher.json`: ids were generated per load, unknown types
dropped, and a file that failed to parse showed the default tree.

### Decision

- Row menus on every Launcher level (right-click, Menu key, the row's ⋮
  button), in the snippet menu's section order: Edit (F2), New ▸ (Folder…,
  Separator, Command…, Special Item… disabled until the palette) / Move Up,
  Move Down / Delete (Del). Search results: Edit and Delete. Rows generated
  by `apps` and `power`: Add to Launcher, inserted before the node that
  generated them. Recent files: Open Folder, Copy Path, and Remove from
  History for the system history. The space below the rows: New ▸.
- New items go before the row (as Orchis), or at the end of an empty level.
  Delete is immediate; a folder with items asks first. No undo.
- Edit and New Folder…/Command… open a per-item editor in Settings >
  Launcher (no whole-tree manager); `app` nodes may override `name` and
  `icon`.
- The ⋮ buttons show only while pinned (organize mode, all tabs); menus and
  keys work either way.
- The main window owns the tree and saves it; Settings sends events. Saving
  is atomic, writes every id, keeps items it cannot read (unknown types,
  invalid fields) and other top-level keys as written, and moves `commands`
  to `items`. Edits find nodes by id; when the file changed on disk, it is
  read again first. While it fails to parse, menus only offer to open the
  Launcher settings.
- The menu stays a child of the main window, opening from the window's edge
  at the level row's height: a grabbing popup on a non-grabbing one (a
  level) is dismissed at once, and a popover cannot point outside its
  parent. While
  a menu or the delete dialog is open, pointer moves do not change the
  levels and focus loss does not close them (ADR-036).

### Consequences

**Positive**: items are edited where they are seen; hand-written content
that this version does not understand survives edits.

**Negative**: the file is rewritten in uti's formatting; GNOME does not
raise an existing Settings window from the popup, so it is opened anew when
inactive.

## ADR-039

### Organizing by drag-and-drop in the popup

**Date**: 2026-11-27
**Status**: Accepted
**Decision Makers**: Project team

### Context

Launcher items are moved with Move Up / Down only within a level (ADR-038);
Orchis organizes its launcher by dragging, with the launcher kept shown.
Measured in the headless e2e shell (GNOME 51): GTK drags between the main
window and its non-grabbing levels work with RemoteDesktop input, the window
loses `is-active` during a drag, and ordinary pointer motion events stop.

### Decision

- Rows can be dragged only while pinned (organize mode, ADR-038), so a drag
  never hides the popup. While dragging, focus loss does not close the open
  levels either.
- Launcher: tree rows move; rows of generated menus (apps, categories, power
  actions) are copied as "Add to Launcher" does; recent files and search
  results are not draggable. Drops go to the root (not while searching) and
  to folder levels of the tree, never into the dragged node itself.
- A folder row's top and bottom quarters drop before or after it, its middle
  drops at the end of the folder; other rows split in halves. An insertion
  line (accent line with a dot) marks the spot, a folder row is outlined;
  spots that would change nothing show nothing.
- Spring-loading: resting on a folder's middle for the hover delay (300 ms)
  opens it; other rows close the open level after the same delay (ADR-037
  rules, `Tree::drag_hover`). Levels closed during a drag are only hidden
  until it ends, since the dragged row may be in one.
- The drop is applied when the drag ends (rebuilding the rows during the
  drop would destroy the drag's source), with a timeout in case the source
  never reports the end.
- Snippets: rows reorder the same way; Move Up / Down stay for the keyboard.
  Lists near their edges scroll while dragging.

### Consequences

**Positive**: items are arranged where they are seen, across levels.

**Negative**: an unpinned popup cannot be organized by dragging; drag feel
(start threshold, delays) is only checked on real hardware.

## ADR-040

### Special item palette

**Date**: 2026-11-27
**Status**: Accepted; renamed "Add Items" and clicks only select (ADR-043)
**Decision Makers**: Project team

### Context

Orchis adds special items (power actions, OS functions) by dragging them from
a small palette window onto its pinned launcher. uti could already copy rows
of generated menus (ADR-039), but folders, separators and GNOME Settings
panels had no source, and a `gtk::DropDown` inside a non-grabbing popover
closes at once (ADR-038).

### Decision

- New ▸ Special Item… (and Settings > Launcher > Add Special Items) opens a
  palette: a non-grabbing popover left of the popup, styled like the levels,
  with icon tabs per category, the items, a drag hint and a close button.
  It is not a separate window, so the extension needs no changes.
- Categories: Basic (folder, separator), Applications (the menu and one per
  category with apps; single apps come from the Applications menu), Power
  and Session (the menu and each action), GNOME Settings (one `command` per
  hidden `gnome-*-panel.desktop` running `gnome-control-center`).
- Rows are dragged as copies with the ADR-039 drop rules. Enter or a
  double-click adds the selected item before the row the palette was opened
  on (the root's end from Settings); the spot follows later edits by node
  id (`edit::Anchor`).
- Opening pins the popup; closing unpins it if it was unpinned before.
  Unpinning, hiding the popup or leaving the Launcher tab closes it.
- Keys: the palette never takes GTK focus; while it has the keys (`Nav`
  focus), Left/Right switch categories, Up/Down select, Esc closes. A click
  on a Launcher row gives the keys back to the levels.

### Consequences

**Positive**: every item kind can be added without editing JSON, by mouse or
keyboard.

**Negative**: near the screen's left edge GTK flips the palette to the right,
over the levels; the panel list follows the installed GNOME Settings.

## ADR-041

### File, folder, link and recent-files items; drops from other apps

**Date**: 2026-11-28
**Status**: Accepted
**Decision Makers**: Project team

### Context

Orchis registers files, folders and apps by dragging them from Explorer onto
its pinned launcher, and lists folders as cascading menus. ADR-037 planned
`directory`, `file`, `url`, `recent` and `snippets` nodes; the phase 1 spike
never saw a drop from Nautilus. Its drop target took only `G_TYPE_STRING`,
which Nautilus (a `GdkFileList`, sent as `text/uri-list`) never offers.
With `GdkFileList` accepted, drops from another GTK 4 app arrive in the
headless e2e shell, at the root and in levels.

### Decision

- Node types: `file` {path}, `directory` {path}, `url` {url}, each with
  optional `name` and `icon`; `recent` {name}. Paths under home are saved
  with `~`; a `directory` path may be a URI (`trash:///`). Names default to
  the file name or the link's host; a link's icon is that of the default
  app for its scheme.
- A `directory` level is read when it opens: "Open This Folder", a
  separator, subfolders (which cascade the same way), then files, by name
  ignoring case, hidden (`.x`) and backup (`x~`) entries left out. Past 200
  entries a last "N More…" row opens the folder in the file manager.
  Listed rows offer Open Folder, Copy Path and Add to Launcher, and are
  dragged as copies (ADR-039).
- `recent` lists the system history of every app, newest first.
- Files, links and listed files open with their default app; folders in the
  file manager. New ▸ gains File Link…, Folder Link… and Web Link…; their
  editors have a file chooser for the path.
- The palette (ADR-040) gains Places: home, XDG user directories, local GTK
  bookmarks, the trash and recent files.
- No `snippets` node: snippets are used from their own tab.
- Drops from other apps (only while pinned, as ADR-039): the drop target
  takes `GdkFileList` and text; text counts only when every line is a URI.
  It always answers COPY, so the source app never deletes what was
  dragged. A folder becomes `directory`, the desktop file of an installed
  app `app`, another file `file`, any other URI `url`; several in order.
  Insertion line and spring-loading work as for rows. Such a drag reports
  no end: it ends at the drop, or when no motion follows a leave within
  300 ms. The e2e checks drag from `tools/e2e/drag-source.js`, a second GTK
  app offering what Nautilus and browsers offer.

### Consequences

**Positive**: anything Files or a browser can drag becomes a launcher item;
folders can be browsed from the popup.

**Negative**: a large or slow folder is read on the UI thread when its level
opens; links are named after their host (the page title needs
`text/x-moz-url`); Nautilus, browsers and the trash are only checked on
real hardware.

## ADR-042

### Localized main window

**Date**: 2026-11-30
**Status**: Accepted
**Decision Makers**: Project team

### Context

Only the settings window was translated (ADR-027's settings-only scope,
kept by ADR-030). With `language` set to `ja`, the popup's menus, palette,
generated rows and dialogs stayed English next to Japanese settings.

### Decision

- The main window uses the same tables (`data/i18n/<lang>.json`, keys under
  `main.`) through `i18n::t`, with the language set at start and when it
  changes (`i18n::set_language`); the settings window keeps passing its
  language to `tr`. Changing the language re-labels the open popup.
- Pure enums return keys (`MenuItem::key`, `Category::key`,
  `PowerAction::key`, `PaletteCategory::key`); tests check every key in
  every language.
- Names saved into `launcher.json` from the palette (New Folder, Home,
  Trash) are saved in the language of the moment; items without a name
  (Applications, Power, Recent Files) follow the language.
- The e2e checks run in English by default (`E2E_LANG`) and pick menu
  entries by action, not label.

### Consequences

**Positive**: one language across the popup and settings.

**Negative**: renamed items do not follow later language changes; the
window title stays `uti` (the extension looks for it).

## ADR-043

### Editing items beside the popup; flat row menus

**Date**: 2026-11-30
**Status**: Accepted (changes ADR-038 and ADR-040)
**Decision Makers**: Project team

### Context

The real-hardware check of ADR-038..041 found the editing unintuitive: each
edit opened the Settings window, new items hid in a sliding "New ▸"
submenu, and the palette added an item on any click. Measured in the
headless e2e shell: text typed while a non-grabbing popover's entry has the
focus reaches the entry (Enter and Esc too), and the popup stays active; a
grabbing popover takes the window's focus, which hides the unpinned popup;
a file chooser does too.

### Decision

- Row menus have no submenu: Edit (F2) / Add Folder…, Add Separator, Add
  Command…, Add File…, Add Folder Link…, Add URL…, All Items… / Move Up,
  Move Down / Delete. The space below the rows offers the add section.
  Snippets: Edit, New Snippet… / moves / Delete.
- Edit and the Add…/New entries open an editor beside the popup, where the
  palette opens: a non-grabbing popover with the item's fields (the former
  Settings pages' fields; choices are inline radio rows, since a drop-down
  inside a non-grabbing popover closes at once). Enter in a field saves,
  Ctrl+Enter in a snippet's text, Esc cancels; Save is off while the fields
  are invalid. New items and snippets go before the row the menu was
  opened on (the end of an empty level or list); the place follows other
  edits (`edit::Anchor`).
- The editor closes when the popup hides, another tab is shown, or the
  palette opens (and the other way round). While its file chooser is open,
  focus loss is ignored as for menus (ADR-036).
- Settings keeps links only: Snippets opens `snippets.json`; Launcher opens
  the palette or `launcher.json`, or resets it to the default items after
  asking (also when it fails to parse).
- The palette is "Add Items": a title, the category tabs and name, and a
  hint; as wide as `Size::panel_width` for every category. A click only
  selects; items are added by dragging or Enter.

### Consequences

**Positive**: items are edited without leaving the popup, by mouse or
keyboard; new items appear where the menu was opened.

**Negative**: no list of all snippets or launcher items in Settings; input
methods in the non-grabbing editor are only checked on real hardware.

## ADR-044

### Resizing the pinned window

**Date**: 2026-12-08
**Status**: Accepted
**Decision Makers**: Project team

### Context

The popup had one fixed size per `theme.size`: a Launcher with more items
than fit had to be scrolled, and long texts were cut.

### Decision

- The window is resizable in both directions while pinned, the mode for
  arranging items (ADR-039). Unpinned it stays fixed, so a click near an edge
  does not resize it.
- Each `theme.size` keeps its own size (`theme.windowSizes`); it stays a
  density with a default size. Settings > Appearance resets the current one.
- A size set by the user is used as is; only default sizes are trimmed to
  whole rows.
- The window is never maximized.

### Alternatives Considered

1. A height that follows the Launcher's items: prototyped; it needs a limit
   and rules for the other tabs and searches, and leaves the width fixed.

### Consequences

**Positive**: one mechanism for width and height, in every tab.

**Negative**: the window does not follow items added later; a resized list
may end in a partial row.

## ADR-045

### Windows: the same GTK app with a Win32 desktop layer

**Date**: 2026-12-21
**Status**: Accepted (updates ADR-007)
**Decision Makers**: Project team

### Context

uti should run on Windows, including office PCs where nothing can be
installed. The GTK app already built and started on Windows (gvsbuild, MSVC);
everything D-Bus provides on Linux (double Ctrl, placement, above, clipboard
watch, panel menu) was missing. A Slint rewrite was prototyped for
comparison (PR #253): a single small exe, but a second UI to maintain.

### Decision

- Keep one UI: GTK4 and libadwaita on every platform.
- Put everything the window needs beyond GTK behind `desktop::Desktop`:
  `desktop/gnome.rs` (extension and daemon over D-Bus) and
  `desktop/windows/` (Win32: low-level keyboard and mouse hooks or
  `RegisterHotKey`, the HWND for placement and focus, a clipboard listener,
  a tray icon). Linux chooses at run time (room for a Wayland-protocol
  backend for KDE and wlroots), Windows at compile time.
- OS services (autostart, paths, files, power) live in `sys/<service>/`
  with `linux.rs` and `windows.rs`; `#[cfg]` stays at file level.
- Logic both the daemon and the Windows hooks need (double Ctrl, double
  click, virtual keys) moves to the `uti-core` crate.
- Ship Windows as a portable zip (exe, GTK DLLs, icons) built in CI from
  gvsbuild's prebuilt GTK. A `data` folder next to the exe holds settings
  and history; without it they go to `%APPDATA%\uti`.
- `hotkey` in `config.json` replaces the keyboard hook with
  `RegisterHotKey`, for PCs whose security software flags keyboard hooks.

### Alternatives Considered

1. Slint UI for Windows (PR #253): single exe of about 9 MB, but two UIs.
2. MSYS2 GTK (GNU target): works, but bundles about twice the DLLs.

### Consequences

**Positive**: one UI and its tests serve both platforms; the GNOME path is
unchanged in behavior.

**Negative**: a zip of about 15 MB; Windows behavior (IME, focus, HiDPI,
security software) is only checked on real PCs; the launcher lists GIO's
registered Windows apps rather than the Start menu.

## ADR-046

### Release channels: Windows zips, Scoop, winget and the AUR

**Date**: 2026-12-21
**Status**: Accepted
**Decision Makers**: Project team

### Context

Releases only reached Fedora (COPR). Windows users had to take the zip from a
CI run, and Arch users (Omarchy included) had nothing.

### Decision

- One release (`release/vX.Y.Z` merge) publishes every channel from
  `release.yml`; the jobs live in that workflow because a release created with
  `GITHUB_TOKEN` starts no other workflow.
- Windows: two zips per release. `-portable` keeps `data\` for copies that
  run from anywhere; the plain one leaves it out, so package managers, which
  replace the folder on upgrade, keep settings in `%APPDATA%\uti`.
- Scoop: an own bucket repository with the Excavator auto-update of
  ScoopInstaller's BucketTemplate; the release attaches a filled `uti.json`
  as the first manifest. Scoop installs per user without admin rights.
- winget: `winget-releaser` (Komac) opens the update PR in winget-pkgs; the
  first version is submitted by hand. Zip with a portable nested installer.
- AUR: the release pushes `packaging/aur` (split package like the RPM spec,
  built from the tag tarball) with an AUR SSH key.
- Each publisher warns and skips when its secret is missing.

### Alternatives Considered

1. Ubuntu PPA: builds offline with Ubuntu's Rust and needs vendoring; a
   `.deb` attached to the release is the cheaper route if Ubuntu is wanted.
2. Homebrew: waits for macOS support.
3. Scoop manifest in this repository: needs a workflow push to the protected
   `main`.

### Consequences

**Positive**: a tag reaches Fedora, Windows (zip, Scoop, winget) and Arch.

**Negative**: two more secrets (`WINGET_TOKEN`, `AUR_SSH_PRIVATE_KEY`) and a
bucket repository to keep; the release jobs only run on a real release.

## ADR-047

### KDE Plasma and other layer-shell compositors: a Wayland desktop layer

**Date**: 2026-12-21
**Status**: Accepted (extends ADR-045)
**Decision Makers**: Project team

### Context

Outside GNOME, nothing placed the popup, kept it above, watched the
clipboard or showed a menu: the extension does that inside GNOME Shell.
KDE Plasma (6.5+), wlroots compositors, Hyprland and COSMIC all offer the
layer shell and data control, so one implementation covers them; only the
pointer position has no common protocol.

### Decision

- Add `desktop/wayland/`, chosen at run time when the compositor has the
  layer shell and `XDG_CURRENT_DESKTOP` is not GNOME. The daemon client moves
  to `desktop/daemon.rs`, shared with `gnome.rs`.
- The popup is a gtk4-layer-shell surface on the overlay layer, placed with
  margins from the pointer's monitor; without a pointer position it is
  centered.
- Clipboard watch: `ext-data-control-v1`, falling back to
  `wlr-data-control-unstable-v1`, on a separate Wayland connection
  (wayland-rs) in a thread, so GTK's connection is untouched.
- Panel menu: a StatusNotifierItem and dbusmenu served with GIO on the
  app's bus connection, not a crate (ksni would add zbus and an async
  runtime next to GIO).
- Pointer position: a `CursorLocator` per compositor. KWin runs a one-shot
  script that reports `workspace.cursorPos` and whether the desktop is under
  it; Hyprland answers on its IPC socket; others have none.
- Keyboard: on demand on KWin (a click elsewhere hides the popup as on
  GNOME) and Hyprland; exclusive while unpinned elsewhere, because Sway
  drops an on-demand surface's focus whenever it rearranges layers. Except
  on KWin, invisible surfaces under the unpinned popup take outside clicks.

### Alternatives Considered

1. Ordinary toplevels with compositor window rules: no placement at the
   pointer, and each compositor needs its own rules.
2. ksni for the tray: less code, but a second D-Bus stack.

### Consequences

**Positive**: KDE Plasma gets placement at the pointer, always-on-top,
clipboard history and a tray icon without an extension; Hyprland too;
Sway and COSMIC get all but the pointer position.

**Negative**: the app links gtk4-layer-shell on Linux (RPM build and
runtime dependency); popovers and the item editor on a layer surface, and
focus with real input, are only checked on a real Plasma session.

## ADR-048

### Debian and Ubuntu: .deb files on the GitHub Release

**Date**: 2026-12-21
**Status**: Accepted (extends ADR-046)
**Decision Makers**: Project team

### Context

uti needs GTK 4.22 and libadwaita 1.9 (GNOME 50). Ubuntu 26.04 and Debian
testing have them; Debian 13 and Ubuntu 24.04 do not.

### Decision

- `packaging/deb/build.sh` packages release binaries into `uti`,
  `uti-daemon` and `gnome-shell-extension-uti` (the same split as the RPM
  and AUR packages) with `dpkg-deb`; library dependencies come from
  `dpkg-shlibdeps`, plus the GTK and libadwaita minimums.
- `release.yml` builds them in `ubuntu:26.04` with rustup and attaches
  them to the GitHub Release; CI builds and installs them on packaging PRs.
- Targets: Ubuntu 26.04 and later, Debian testing. Debian 13 stays out
  until the minimum libraries are lowered.

### Alternatives Considered

1. A Launchpad PPA: rejected as too old in Rust, which was wrong; added in
   ADR-051.
2. Flatpak: no library problem, but the daemon must be on the host and
   the launcher would start apps through `flatpak-spawn --host`.

### Consequences

**Positive**: Ubuntu (and its flavors) and Debian testing users install
with apt from a release download.

**Negative**: no apt repository, so no automatic updates; Debian testing
gets packages built on Ubuntu, which works while both use the same
library package names and testing's glibc is not older than Ubuntu's.

## ADR-049

### Omarchy: a toggle command and the theme's accent

**Date**: 2026-12-21
**Status**: Accepted (extends ADR-047)
**Decision Makers**: Project team

### Context

Omarchy (Arch with Hyprland) users bind actions to keys in their
Hyprland config, and Omarchy themes set colors for every app from one
`colors.toml`. Hyprland 0.55 moved its config to Lua. Omarchy sets GNOME's
light / dark preference, but nothing libadwaita reads carries the accent.

### Decision

- `uti --toggle` calls the running uti's `toggle` action over D-Bus
  (`org.freedesktop.Application.ActivateAction`) and exits; without one it
  starts shown. On Windows the running uti gets a window message instead.
- On the Wayland path, when `~/.local/state/omarchy/current` (Omarchy 4)
  or `~/.config/omarchy/current` exists, the theme's `accent` becomes
  libadwaita's `--accent-bg-color` (text black or white by contrast), and
  a directory monitor reloads it after a theme switch.
- The README gives Hyprland (Lua and `hyprland.conf`) and Omarchy bindings.

### Alternatives Considered

1. GApplication remote activation (`register` + `activate_action`): works
   but warns about unregistering on exit; a direct D-Bus call is quieter.
2. Honoring `theme.accentColor` from uti's config: one more setting to
   keep in step with the desktop theme by hand.

### Consequences

**Positive**: one key binding line on Hyprland; the popup matches the
Omarchy theme and follows switches.

**Negative**: tied to Omarchy's file layout, which changed in 4.0; if it
moves again, uti falls back to libadwaita's default accent.

## ADR-050

### What "works" means is a list, checked on every desktop before a merge

**Date**: 2026-12-22
**Status**: Accepted
**Decision Makers**: Project team

### Context

uti runs on five desktops and as packages, and nobody can try each change
on all of them by hand. Unit tests cover the UI logic, not what the
compositor, other apps and the packages make of it.

### Decision

- `tools/e2e/spec.toml` lists every feature. The scenarios use uti as a
  person would (pointer, keyboard, another app) on GNOME (Fedora 44 and
  45, Ubuntu), KWin, Sway, Hyprland and Windows, and assert each feature.
- The merge gate fails unless every feature was checked and works in each
  environment. What cannot be checked somewhere is listed with the reason.
- CI time is bounded by running desktops and shares of the scenarios in
  parallel, only for the environments a change affects. A scenario that
  fails runs once more, as a busy runner misses delays; the report names it.

### Alternatives Considered

1. A preview channel or "experimental" labels: moves the checking to a few
   users, who may not report.
2. Smoke checks only: missed that levels, menus and focus differ by
   compositor.

### Consequences

**Positive**: a change cannot break one desktop unnoticed; a new feature
needs a line and a check.

**Negative**: CI takes minutes per change that affects the app; real GPUs,
physical keyboards and COSMIC stay unchecked.

## ADR-051

### Ubuntu: a PPA from the same packaging as the .deb files

**Date**: 2026-12-23
**Status**: Accepted (updates ADR-048)
**Decision Makers**: Project team

### Context

The `.deb` files on the release bring no updates. A Launchpad PPA does, as
COPR does for Fedora. ADR-048 ruled it out because Ubuntu 26.04 ships Rust
1.93 while `rust-toolchain.toml` pins a newer one, but that pin is for
development: uti and its locked crates build with 1.93.

### Decision

- `packaging/deb/debian` (debhelper) describes the packages once; the
  release's `.deb` files and the PPA are both built from it, with Ubuntu's
  Rust, so the desktop checks run on what the PPA would build.
- `packaging/deb/ppa.sh` makes a source package with vendored crates for
  every supported Ubuntu release from 26.04 on (`distro-info`), and skips
  what the PPA already has. `release.yml` signs and uploads them.
- The `.deb` files stay on the release for Debian testing.

### Alternatives Considered

1. An own apt repository: signing, hosting and an index to maintain.
2. A newer versioned Rust from Ubuntu's updates (as mise does): the way out
   when a crate needs more than 1.93; not needed yet.

### Consequences

**Positive**: Ubuntu users get updates through apt; arm64 is a setting of
the PPA.

**Negative**: crates that need a newer Rust than Ubuntu's fail CI's
`Debian packages` job; a key and a Launchpad account to keep.

## ADR-052

### Releases appear complete, and channels can be updated again

**Date**: 2026-12-23
**Status**: Accepted (updates ADR-046)
**Decision Makers**: Project team

### Context

The GitHub Release was created first and the Windows zips and `.deb` files
attached later, so a failed build left the latest release without files. A
channel that failed could only be repeated by re-running old jobs, with the
packaging files of the tag.

### Decision

- `release.yml` builds the files first; one job then publishes the release
  with all of them. COPR, winget and the AUR follow the release.
- `workflow_dispatch` updates one channel for a published release, with the
  packaging files of the branch it runs on.

### Alternatives Considered

1. A draft release that each build adds to: needs write access in every
   build job and a step that publishes it.
2. One workflow per channel (as mise has): a release made with
   `GITHUB_TOKEN` does not start them.

### Consequences

**Positive**: the latest release always has its files; packaging can be
fixed without a new version.

**Negative**: Fedora waits for the Windows and Ubuntu builds, and a failure
there holds back the whole release (the tag exists already).

## ADR-053

### Scoop installs from the release, without a bucket

**Date**: 2026-12-23
**Status**: Accepted (updates ADR-046)
**Decision Makers**: Project team

### Context

ADR-046 planned a bucket repository for Scoop: one more repository and
workflow to keep, and users need git to add a bucket. Scoop also installs
from the URL of a manifest, remembers it and reads it again for
`scoop status` and `scoop update`.

### Decision

Users install `releases/latest/download/uti.json`, which every release
carries. There is no bucket.

### Consequences

**Positive**: nothing to set up or keep in step; an update is there as soon
as the release is.

**Negative**: `scoop search` does not find uti.

## ADR-054

### An install script over packages, and `uti --setup`

**Date**: 2026-12-23
**Status**: Accepted
**Decision Makers**: Project team

### Context

`install.sh` worked on Fedora only. Most of it was `dnf`; the rest (the
`input` group, the user service, the GNOME extension) no package can do for
a user, and was described again as manual steps for the other systems.

### Decision

- `install.sh` is the first way the README shows for Linux. It is thin: it
  adds the system's repository (ADR-055) and installs the packages from it.
  Debian, without one, gets the release's `.deb` files.
- Systems without systemd are refused before anything is changed: the daemon
  is a systemd user service.
- `uti --setup` does what is left on Linux, the same after every way of
  installing. It asks for sudo only to add the group, and enables the
  extension in the Shell's settings, which also works before the login that
  makes the Shell see it.
- The script is a file of the release, so it always fits the version it
  installs.

### Alternatives Considered

1. No script, only each system's packages: more steps, and different ones
   per system. They stay as the alternative.
2. Granting the group in a package script: a package cannot know the user,
   and reading all input should be the user's choice.
3. An install script for Windows too: winget, Scoop and the zip cover it.
4. A setup dialog in the app: more to build; the command can become its
   base.

### Consequences

**Positive**: one line to install on each Linux; CI runs it.

**Negative**: `curl | bash` runs code from the web, which some people avoid;
one more file to keep working.

## ADR-055

### Each system's usual package service, and the Open Build Service for Arch

**Date**: 2026-12-24
**Status**: Accepted (extends ADR-046, ADR-051)
**Decision Makers**: Project team

### Context

uti uses the system's GTK and libadwaita, so its packages must be built per
version of the system. Fedora has COPR for that and Ubuntu has PPAs. Arch
Linux has the AUR, but new accounts are closed since June 2026 after
malware waves, without a date for reopening, so Omarchy and Arch had no
package.

### Decision

- Fedora: COPR. Ubuntu: PPA. Arch Linux and what is based on it: the Open
  Build Service, which builds, signs and hosts a pacman repository.
- The Arch packages are built from the PKGBUILD that is ready for the AUR.
  The AUR is added once accounts are open again.

### Alternatives Considered

1. Everything on the Open Build Service (as Albert does): the three
   packagings stay, users of COPR would have to move, and one expired key or
   outage would stop all of Linux.
2. An own signed repository on a static host: no service to depend on, but a
   key and an index to keep. The fallback if the Open Build Service fails.
   GitHub Releases cannot host one: pacman does not find the signatures of
   signed packages after GitHub's redirect.
3. Omarchy's own repository: only for Omarchy, and by its maintainers'
   choice.

### Consequences

**Positive**: `pacman -Syu` updates uti; no server or key of our own; other
systems (openSUSE, Debian) can be added there.

**Negative**: the key of the project expires unless extended (every release
does); no arm64 for Arch; one more account.

## ADR-056

### The merge gate is the quality check

**Date**: 2026-12-24
**Status**: Accepted (extends ADR-050; changed by ADR-057)
**Decision Makers**: Project team

### Context

Nobody tries changes by hand, so a green merge gate has to be enough to
merge. It was not: a job skipped by a wrong path pattern counted as passed,
a scenario that failed at first could pass, ten of 17 jobs could hang for
GitHub's six hours, and `main` ran all checks again after each merge, which
made the next pull request wait for runners.

### Decision

- Jobs are picked by tested rules in `tools/ci/jobs.py`; a file without a
  rule gets every job. The gate needs each picked job to pass.
- A scenario has to work at the first try. The second one stays, to tell a
  busy runner from a plain bug.
- Every job has a time limit, and a test checks that.
- A release is rehearsed on pull requests: `release.yml` and `ci.yml` call the
  same workflows for the builds and the same check of the files. The tag
  comes after both, so a failed build does not use up a version (0.11.0 did).
- All packages compile without optimizations on pull requests, except on those
  of a release.
- Every command block of `README.md` runs as it stands (`tools/readme/`), or
  `blocks.toml` says why it cannot. Its hosts are replaced by name, so
  `install.sh` has no settings for tests.
- What is written by hand in two places is compared by a test: jobs, recipes,
  paths, options and versions in the docs (`tools/ci/test_docs.py`).
- Tests are tested: cargo-mutants breaks `core/` and `app/src/state/`, in the
  changed lines on pull requests and everywhere weekly.
- A new operation without a scenario fails: the app logs its messages, and
  `summary.py` compares them with the enums in the source.
- The scenario `look` saves pictures of uti alone, the same bytes each time. `look.py`
  lists those that differ from main in the comment on the pull request. It does
  not fail: whether a change is meant, only a review can say. No pictures in
  the repository, which would change with every font of the distributions. Those
  of other scenarios are not compared: 11 of 233 differed between two runs of
  the same code, by a row or button lit or not yet; of `look` 0 of 160.
- Scenarios are tests of `cargo test` (`e2e/`), one executable that takes the
  place of gjs, Node, Python and PowerShell. CopyQ and niri also test with the
  language and runner of the app. No framework: none drives GTK 4 in Wayland
  compositors and on Windows. A test runner like nextest would add nothing, as
  each scenario gets a desktop of its own from `run.sh`.
- Scenarios wait for a state. Nine tenths of their time went to waits that
  were meant to be long enough, and still were not on a busy runner.
- The JavaScript is not type-checked: that took Node and 67 packages. Biome
  reports names that are not defined, and the scenarios run the lines of the
  extension, `disable()` included, in each supported GNOME Shell.
- `REVIEW.md` lists what stays with the review: whether sentences in the docs
  are true, the look, and whether expectations are right. The `merge` skill
  runs it in the session that merges. Not in CI: a public repository would
  spend a personal plan there. No hooks in `.claude/settings.json` either:
  cloud threads of a project do not run them.
- A weekly check asks the stores for the latest release. Stores that have no
  uti yet are on a list, which has to shrink when they do.
- `main` is not checked again when the merged branch had all of it: the
  checks were of the same tree.
- Runners share the scenarios by how long each takes (`spec.toml`). Checks of
  seconds are steps of another job, not jobs that take a runner.
- Jobs start from containers with their packages, tagged with a hash of what
  is installed. They save the time of the mirrors and their failures; a run
  that finds none installs the packages itself, so nothing depends on them.
- Checks get faster along with every change to them. The goal is five
  minutes for a pull request, waiting included.

### Alternatives Considered

1. Every job on every pull request (as Ghostty does): no rules to get
   wrong, but too slow with 20 runners at a time.
2. GitHub's merge queue: only for repositories of organizations.
3. Reruns that turn a check green (as GitHub itself does): hides real bugs;
   most first failures here were some.
4. Playwright: drives web pages and Electron only. A service or tool that
   compares pictures (odiff, reg-suit): for pictures that never come out
   quite the same; these do.

### Consequences

**Positive**: a wrong rule or a hanging mirror shows up at once.

**Negative**: a busy runner can close the gate; a new kind of file runs
every job until it has a rule.

---

## ADR-057

### A review ends with a decision on every finding

**Date**: 2026-12-26
**Status**: Accepted (updates ADR-056; changed by ADR-058)
**Decision Makers**: Project team

### Context

`/code-review` on four merged pull requests, all with a green gate and from
before the `merge` skill, found 15 problems; 10 were still in `main`. So a
green gate shows that what the tests describe still works, not that there are
no bugs. But a review finds something else each time it runs, and without an
end or an effect it is only advice.

Others have the same problem:

- [Anthropic](https://claude.dev/blog/solving-code-review-at-anthropic/) had
  a pull request with more than 50 rounds. About 59% of what the reviewer kept
  reporting was code that was there in its first round. Now every finding is
  fixed or closed with a reason before the merge, later rounds see only
  the new commits, the third one questions the approach, and what comes up
  again and again becomes a lint or an instruction.
- The Linux kernel [keeps old bugs apart](https://lwn.net/Articles/1099594/)
  from the review of a patch.
- [curl](https://daniel.haxx.se/blog/2026/05/11/) scans all of its code again
  and again, and new problems get harder to find.

### Decision

- A merge needs a green gate and a decision on every finding: fixed, wrong,
  left because it is rare and its fix would be complicated, or moved to a pull
  request or issue of its own.
- A second review sees only the fixes. After three, the approach changes.
- A fix covers the kind of problem in all of uti, and adds a check for it. That
  is how findings make the gate better.
- Old bugs do not hold up a merge. The `review-main` skill looks for them, two
  parts of the code a week.

### Alternatives Considered

1. Review until nothing is found: never ends.
2. The review as a job of the gate: decided against in ADR-056, and a check
   that gives another result for the same code would close the gate at random.
3. Scoring the review on old bugs (`/eval-builder`): wants 20 pull requests
   with a known bug and three reviews of each. Too much for this project now.

### Consequences

**Positive**: findings have an effect, and reviews end.

**Negative**: what the first review misses is not looked for again before the
merge, only by `review-main`. Nothing enforces the decisions but the skill.

## ADR-058

### Minor old bugs are neither fixed nor filed

**Date**: 2026-12-29
**Status**: Accepted (updates ADR-057; changed by ADR-059)
**Decision Makers**: Project team

### Context

A review of two parts of `main` filed 12 issues at once. Four of them needed rare timing or an odd use,
and trying again put them right. An issue costs attention each time someone reads the list, and nobody
would have fixed these four before the others.

Others decide this at once instead of keeping a list: [Linear](https://linear.app/now/zero-bugs-policy)
fixes a bug now or closes it for good, and so does
[Redgate](https://www.infoq.com/news/2020/10/zero-bug-policy-redgate/).

### Decision

A bug that `main` already had is minor if nothing is lost or put at risk, it is rare, and doing it again
puts it right (`REVIEW.md` has the exact words). It is not fixed and gets no issue, only a line in the
notes of the reviews. In doubt it is not minor. What a change brings in is still fixed before the merge.

### Alternatives Considered

1. An issue with a label for low priority: the list grows, and nobody works on its end.
2. Fix everything that is real: each fix can break something else, for a bug that hardly anyone meets.

### Consequences

**Positive**: an open issue is a bug that is going to be fixed.

**Negative**: a user who meets a minor bug finds no issue about it. If one reports it, it is not rare, and
is looked at again.

---

## ADR-059

### Known bugs that are not fixed are closed issues

**Date**: 2026-12-29
**Status**: Accepted (updates ADR-058)
**Decision Makers**: Project team

### Context

Reviews by an AI find the same old bug again and again, in other words each time. What was decided about it
was in three places: a list in `REVIEW.md`, notes outside the repository, and closed issues. Nobody else
could read the notes, and a review had to know all three.

[typescript-eslint](https://typescript-eslint.io/maintenance/issues) closes what it will not do with the
label `wontfix` and a reason, so that the next report finds the answer. The
[sweeper of VS Code](https://code.visualstudio.com/blogs/2026/12/10/vscode-sweeper) found only about half of
the duplicates by searching for words.

### Decision

A bug that is left or minor becomes an issue with the label `wontfix` and is closed at once, with its place,
the reason, and what would change the decision. A review reads all of them before it files anything.
`REVIEW.md` has the rules and no list of its own. Security problems stay out, as before.

### Alternatives Considered

1. Notes outside the repository (ADR-058): only one user's Claude can read them.
2. A list in the repository: each entry needs a pull request, and nobody can answer to it.
3. Open issues with a low priority: decided against in ADR-058, the open list has to stay short.

### Consequences

**Positive**: one place to look, also for users. An open issue is still a bug that is going to be fixed.

**Negative**: reading all of them costs more with each one.

---

## ADR-060

### Glass only where the desktop blurs, and pictures checked against what they should show

**Date**: 2027-01-01
**Status**: Accepted
**Decision Makers**: Project team

### Context

The popup looked like any libadwaita window, and frosted glass was wanted on every desktop. An app cannot
blur what is behind it, only ask the compositor, and not each can: GNOME 50 and Sway 1.12 do not.

The comparison of pictures with those of main finds what changed, not what was wrong from the start: dark
on Windows had black text for three releases.

### Decision

- One look, which replaces the old one: window, tabs, search entry and rows with the same gaps and corners
  that fit, and the accent color as a light tint for the selected row of every list.
- `theme.glass` is on by default and has no opacity to choose. uti asks the desktop whether it blurs, and
  is opaque where it does not: text on a clear window is hard to read. Settings then says so.
- `theme.colorScheme` is a new key. `theme.color` was ignored for years while uti wrote its default, `dark`,
  into every file: reading it now would turn everyone dark.
- The scenario `appearance` knows the colors and gaps uti should have and looks for them in pictures of the
  popup and of the screen, over black and white stripes.

### Alternatives Considered

1. The old look as a setting: twice the styles to keep right, for a small difference.
2. Glass without blur: unreadable over other text.
3. Acrylic on Windows, asked of the Desktop Window Manager by uti itself. Tried: it fills the native window,
   which is 12 pixels larger on each side than what GTK draws, and the machines of CI only show its plain
   gray, so that nobody would see whether it is right. uti waits for a GTK that does it.
4. An opacity setting: each value needs its own check that text stays readable.

### Consequences

**Positive**: a wrong color fails the gate on the desktop that has it, also the first time.

**Negative**: a new version of libadwaita with other colors needs the scenario changed. KWin draws the screen
only with a graphics card, so its glass is not seen in CI.

---

## ADR-061

### Pinning changes nothing in the rows

**Date**: 2027-01-01
**Status**: Accepted (updates ADR-038)
**Decision Makers**: Project team

### Context

Pinned rows had a ⋮ button for their menu (ADR-038). It took its width from every row, so texts were cut
earlier than in the unpinned popup, and pinning looked like entering a mode for editing.

### Decision

Rows have no button. Their menu opens with a right click, the Menu key or Shift+F10, pinned or not. What
else pinning allows, dragging rows and the window's edges, shows nothing until it is used.

### Alternatives Considered

1. A "⋮ Menu" button beside the key hints, as the action bar of Raycast: far from the row it is for, and
   nothing says what it does.
2. Buttons that show only under the pointer: GNOME's guidelines advise against actions that only hovering
   reveals, and the row still changes.

### Consequences

**Positive**: the pinned popup looks like the one that is used.

**Negative**: the rows themselves do not show that they have a menu; the hints under them do (ADR-062).

---

## ADR-062

### Three hints under the list, and a list of all keys

**Date**: 2027-01-01
**Status**: Accepted
**Decision Makers**: Project team

### Context

A line under the list named up to four keys of the tab. In a popup 200 wide, the smallest, or with text at
150%, its end was cut. It changed with each tab, and left out the one thing that nothing else in the popup
shows since ADR-061: that a right click on a row opens a menu, which names the keys of its entries.

### Decision

The line is the same on every tab: 1-9 to choose, right-click for the menu, Ctrl+? for the keys.
Where it does not fit, 1-9 goes first, as the rows show their numbers, and then the word after Ctrl+?. The
widths follow the size of the text.

Ctrl+?, GNOME's standard key for it, a click on that hint and a row in Settings > General open the list
of keys (`AdwShortcutsDialog`) over Settings. It starts with the ways to open the menu, and leaves out what
anyone tries, such as Enter and Esc, to stay short.

"Right-click" stays, although GNOME's guidelines avoid the names of buttons: "secondary button" and "Shift+F10"
say less to most people. The list names the other ways. A finger that stays on a row opens the menu, too:
the `more` button of ADR-038 was the only way to it on a touchscreen.

### Alternatives Considered

1. No hints at all: a new user would see neither the menu nor the list.
2. A menu button beside the hints: it says less than "Right-click" and is cramped.

### Consequences

**Positive**: nothing is cut, and there is room to say what a key does.

**Negative**: keys for one tab are a step away.

---

## ADR-063

### Deleting can be undone, and standard keys

**Date**: 2027-01-01
**Status**: Accepted (updates ADR-038)
**Decision Makers**: Project team

### Context

uti was compared with the [GNOME Human Interface Guidelines](https://developer.gnome.org/hig/).
Deleting a copy, a snippet or a launcher item was immediate and final, and Enter confirmed deleting a
folder; the guidelines want an undo or a question for each, and no destructive action on Enter. `S` on the
list of copies adds one to the snippets without a word, also when it was meant to start a search. The usual
keys for settings and for closing a window did nothing.

### Decision

- A toast offers Undo after each deletion, also with Ctrl+Z. All that was deleted while one was shown
  comes back together. What is offered is only in memory, and gone with the toast.
- A folder with items still asks first, and so does resetting the launcher. Enter cancels: uti gives Cancel
  the focus itself, as GTK 4.24 gives it to the last button.
- Ctrl+D adds to the snippets: the guidelines' key for adding a bookmark. A toast says so and offers Undo.
  Digits still pick at once; they are what makes uti quick.
- Ctrl+, opens Settings. Ctrl+W closes it, and hides the popup.

### Alternatives Considered

1. Ask before each deletion: the guidelines prefer undo, and clearing some rows would take twice the keys.
2. Undo until the next deletion or exit: a deleted copy may be a password, which should not stay around.
3. Keep `S` and only say that it added a snippet: a search for "switch" would still look for "witch".

### Consequences

**Positive**: a wrong key loses nothing, and every letter starts a search.

**Negative**: `S` no longer adds, which users of earlier versions have to learn. A recent file removed from
the system's history does not come back: that list is not uti's.

---

## ADR-064

### The gate stops a change of the look until the owner approves it

**Date**: 2027-01-01
**Status**: Accepted (updates ADR-056)
**Decision Makers**: Project team

### Context

A green gate is meant to be enough to merge, but for the look it was not: pictures that differ from main
were only listed. The scenario `appearance` (ADR-060) knows some colors and gaps, not whether a change was
wanted or is beautiful. Of the 19 pull requests merged since the pictures are compared, 6 had differences:
3 real ones, one of the version number, and 2 that had nothing to do with the change.

[Flutter](https://github.com/flutter/flutter/blob/master/docs/contributing/testing/Writing-a-golden-file-test-for-package-flutter.md)
does not merge a change of its pictures before someone approves them.
[egui](https://github.com/emilk/egui) keeps the right pictures in the repository.

### Decision

- Any picture of the scenario `look` that is changed, new or gone fails the job "Results by desktop", until
  the owner of the repository approves it in a comment. The comment names an ID made of these very
  pictures, so a later commit that changes them again needs a new approval.
- The right pictures are those of main: nothing gets there without approval. None are in the repository.
- What changed without reason is fixed at its source: pictures wait for the icons of the apps and are taken
  without animations, and Settings shows no real version in them.

### Alternatives Considered

1. Pictures in the repository: 160 more files with each change of the look, and a new file is easily
   committed without a look at it.
2. A service such as [Argos](https://github.com/argos-ci/argos): another account and dependency.
3. Required reviewers of a GitHub environment: a button in another place than the pictures.
4. Ignoring small differences: needs a decoder of PNG files, and hides a line that moved by one pixel.

### Consequences

**Positive**: nothing changes the look unnoticed, and a green gate also stands for it.

**Negative**: an AI that works with the account of the owner can write the comment itself; only its rules
forbid that. Desktops other than Sway and Windows, and what no picture shows, are not covered. An update of
GTK or a font changes pictures as well, and has to be approved.

---

## ADR-065

### uti brings its icons, under names of its own

**Date**: 2027-01-01
**Status**: Accepted
**Decision Makers**: Project team

### Context

uti took its symbolic icons from the icon theme of the desktop. On KDE that is Breeze, also if GNOME's
Adwaita is installed, and GTK does not look there for what Breeze lacks: the pin button and "Appearance" in
Settings had the sign for a missing picture, and the other icons were Breeze's.
[Apps of GNOME have met the same](https://bugs.kde.org/show_bug.cgi?id=460449). The
[guidelines](https://developer.gnome.org/hig/guidelines/ui-icons.html) let an app carry the icons it uses.

### Decision

- The 40 icons that the code names are copied unchanged from adwaita-icon-theme, as `uti-NAME-symbolic`, with
  the mirrored ones for languages written from right to left. GTK
  asks the theme of the desktop first, so a name that it may have would show its picture.
- They are files in `hicolor` on Linux, as uti's app icon, and in the resource file of the zip on Windows.
- Icons of apps, files and folders, those a user names in `launcher.json`, and those inside the widgets of GTK
  (arrows, window buttons) stay the desktop's.
- The checks on KWin run with Breeze.

### Alternatives Considered

1. A resource inside the program: needs `glib-compile-resources` for the build, on Arch one more package.
2. Adwaita as the icon theme of uti: the icons of apps and files would no longer be those of the desktop.
3. Names that each theme has: there is no such list for the pin, and the pictures would still differ.

### Consequences

**Positive**: the same icons everywhere.

**Negative**: 95 KB more in the packages, and new drawings of GNOME have to be copied. A desktop with another
style of symbolic icons, such as Ubuntu's, has GNOME's in uti.

---

## ADR-066

### Files by subject, at most 800 lines, and decisions apart from widgets

**Date**: 2027-01-02
**Status**: Accepted
**Decision Makers**: Project team

### Context

`app/src/app.rs` had grown to 4,603 lines without a unit test. No review had said so: reviews looked for bugs and
for sentences that are not true.

Of the 117 fixes since 2026-11-15, 46 touched it. Read one by one, 9 of them were wrong decisions that a test without
a screen would have shown, 18 were timing and quirks of GTK and the desktops, 16 concerned the system, icons or the look, and 3 only the checks.
For its size it was not fixed more often than other code with widgets (10 fixes per 1,000 lines; `ui.rs` 14, `settings.rs` 11).
Whether the lists may be made anew was fixed five times after it was introduced. The scenarios ran about 93% of the lines on
GNOME, but take minutes, and some decisions never came up in them.

No bug came from the name of a folder or from which module uses which.

### Decision

- `app.rs` starts the app, receives messages and hands them on. The code for widgets is in `ui/`, a folder for each
  window with a file for each subject, as `impl App` blocks. There is still one loop and one list of messages.
- Seven decisions that were between widgets are in `state/` with unit tests: when new rows have to wait, what one undo
  button undoes, whether something may be dropped, which drag a late signal is about, whether text read from the
  clipboard is a new copy, which row an open menu is of, and what a reload does with a broken file.
- No Rust file has more than 800 lines without its unit tests; a test checks that.
- Reviews ask whether code is where it belongs.

### Alternatives Considered

1. Other names for folders and crates for the layers: more to move, and no bug or slow test would be gone.
2. A test that forbids modules to use each other the wrong way: the same.
3. Only the limit: the next file would grow up to it, with its decisions still between widgets.
4. Another framework, such as Relm4: everything would have to be written again.

### Consequences

**Positive**: what a message does is found by its subject, and the decisions are tested in seconds.

**Negative**: the files in `ui/` share all fields of `App`, so a split does not keep them from using each other.
Timing and quirks of the desktops still need the scenarios. The limit says nothing about whether a split is a good one.
