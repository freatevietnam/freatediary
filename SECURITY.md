# Security Policy

## Supported Versions

We currently support the latest release with security updates.

| Version | Supported |
|---------|-----------|
| 1.x     | ✅ |
| < 1.0   | ❌ |

## Reporting a Vulnerability

**Do not open public issues for security vulnerabilities.**

Instead, send a private report to **freatevietnam@gmail.com** or reach out via the project's private security channel.

Please include:

- A description of the vulnerability
- Steps to reproduce
- Potential impact
- Any suggested fix (optional)

### What to expect

- **Acknowledgment**: Within 48 hours
- **Initial assessment**: Within 5 business days
- **Fix timeline**: We aim to release a fix within 14 days for critical issues

## Security Features

### Encryption

- **File encryption**: AES-256-GCM with AES-NI hardware acceleration
- **Password hashing**: Argon2id (memory-hard, CPU-hard)
- **Key derivation**: SHA-256 chain from Argon2id-derived key
- **Legacy support**: age-encrypted files remain decryptable (backward compatible)

### Vault Lifecycle

```
raw/ (encrypted, at rest)
  → Login → decrypt → mnt/ (decrypted, in use)
  → Lock / Shutdown / Ctrl+C → re-encrypt → raw/
```

- Files are **never** stored unencrypted on disk outside of the active session
- `mnt/` is ephemeral and gitignored
- Ctrl+C triggers safe unmount before process exit

### Authentication

- **Session tokens**: In-memory only, invalidated on logout/shutdown
- **Token persistence**: localStorage with server-side validation on page load
- **Rate limiting**: Login attempts throttled (configurable)
- **No password recovery**: Master password cannot be recovered

### Memory Safety

- Decrypted content is handled in memory only
- Encryption keys are zeroized on drop via the `zeroize` crate
- No plaintext is ever written to disk

## Best Practices for Users

1. **Choose a strong master password** (12+ characters, mixed case, numbers, symbols)
2. **Store your password securely** — it cannot be recovered
3. **Keep your server updated** for the latest security patches
4. **Run on a trusted network** — the server binds to `127.0.0.1` by default
