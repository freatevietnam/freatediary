# Contributing to Freate Diary

Thank you for considering contributing! This project is a secure, encrypted diary application, and we take security seriously.

## How to Contribute

### Reporting Bugs

1. Check the [issues](https://github.com/freatevietnam/freatediary/issues) to see if it's already reported
2. If not, open a new issue with:
   - A clear title and description
   - Steps to reproduce
   - Expected vs actual behavior
   - Server logs (if applicable)
   - Your OS and Rust version

### Suggesting Features

Open an issue with the label `enhancement` and describe:
- The problem you're trying to solve
- How you envision the solution
- Any alternatives considered

### Pull Requests

1. Fork the repository
2. Create a feature branch (`git checkout -b feat/amazing-feature`)
3. Commit your changes (`git commit -m 'feat: add amazing feature'`)
4. Push to your branch (`git push origin feat/amazing-feature`)
5. Open a Pull Request

## Development Setup

```bash
git clone https://github.com/freatevietnam/freate-diary.git
cd freate-diary
cargo build --release
```

## Code Standards

- **Rust**: Follow standard Rust formatting (`cargo fmt`) and clippy (`cargo clippy`)
- **JavaScript**: ES6+ syntax, no external runtime dependencies
- **CSS**: Pure CSS, no preprocessors or CDN utilities
- **No warnings**: All code must compile with zero warnings (`cargo build --release`)

## Security Notes

- Never commit secrets, keys, or password hashes
- All encryption changes must be reviewed by at least one other contributor
- File uploads must never bypass encryption-at-rest
- Vulnerability reports should go to the private security channel (see SECURITY.md)

## Commit Style

We follow [Conventional Commits](https://www.conventionalcommits.org/):

- `feat:` — new feature
- `fix:` — bug fix
- `docs:` — documentation
- `style:` — formatting, styling
- `refactor:` — code restructuring
- `perf:` — performance improvement
- `test:` — adding tests
- `chore:` — maintenance

## License

By contributing, you agree that your contributions will be licensed under the MIT License.
