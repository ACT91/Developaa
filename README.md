# Developaa - Developer Intelligence Platform

A unified developer intelligence platform that connects IDE extensions, a local Rust engine, and a React desktop app.

## Architecture

```
Developaa
├── Desktop (React + Tauri)     - Main interface & analysis display
├── CLI (Rust)                  - Command-line tools
├── Core (Rust)                 - Intelligence engine & coordination
├── VS Code Extension           - Data collector
├── JetBrains Plugin            - Data collector (planned)
└── Neovim Integration          - Data collector (planned)
```

## Components

### Developaa Desktop
- React + TypeScript + Tauri 2
- Project overview and analytics
- Code quality insights
- Development environment diagnostics

### Developaa Core
- Rust engine for processing and analysis
- Local IPC communication
- Data storage and indexing
- Security and permissions

### IDE Extensions
- Lightweight data collectors
- VS Code extension (TypeScript)
- Captures diagnostics, git status, workspace info

## Quick Start

```bash
# Install dependencies
cd apps/desktop
npm install

# Run desktop app
npm run dev

# Build
npm run build
```

## License

MIT
