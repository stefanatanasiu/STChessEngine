# Security Policy

## Supported Versions

This repository is pre-1.0. Security fixes are applied to the `main` branch.

## Reporting A Vulnerability

Please report suspected vulnerabilities privately through GitHub Security Advisories for this repository. If private vulnerability reporting is not enabled yet, enable it before making the repository public.

Do not open a public issue for a vulnerability until a fix or mitigation is available.

## Deployment Notes

- The API binary binds to `127.0.0.1:8080` by default.
- The Docker image binds to `0.0.0.0:8080` for container hosting. Put authentication, authorization, rate limiting, request logging, and TLS termination in front of it before exposing it to untrusted networks.
- The API enforces conservative request size, depth, time, node, and thread limits, but callers can still consume CPU within those limits.
- The static web app is fully client-side and should not contain secrets. Upload credentials belong in CI/CD or Azure CLI sessions, not in static files.
- Generated build outputs in `target/` and `dist/` are intentionally ignored and should not be committed.

## Scope

Security review should include the Rust API service, browser WebAssembly adapter, desktop app, Docker image, GitHub Actions workflows, and Azure/static hosting documentation.