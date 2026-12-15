# Phase 2 report — Copilot integration

Date: 2026-12-15 · Branch: `milestone/phase-2-copilot-integration` · Release: v0.2.0

## Exit criterion
"Real authenticated Copilot conversation works through the adapter." **Met 2026-12-15**: the opt-in live test on this branch signed in through CopilOps' own Copilot home, listed the account's models, sent a message and received the streamed reply.

## Delivered
- Provider adapter over the official `copilot-sdk` with a CopilOps-owned CLI process (ADR-013), signature check, stripped ambient tokens.
- Official browser sign-in; no token passes through CopilOps.
- Conversations with streaming, stop, errors, model choice, persistence and continuation.
- Chat only: no tools in this release.

## Verification
33 Rust tests plus the live test passed on this branch. Unit and end-to-end suites passed when the branch was completed.

## Limitation
Started from a PowerShell 7 terminal, this release can report the Copilot CLI as unsigned (it fails closed). Fixed in v0.3.0.
