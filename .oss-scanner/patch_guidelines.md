# How we would like patches made

## Size and scope of a fix

- Keep the patch as narrow as possible: change the faulty function and the
  smallest shared helper that actually needs to change.
- Do not refactor unrelated code, rename public APIs, or change the documented
  local-first behavior.
- Preserve existing validation, error handling, and fail-closed behavior. Do not
  replace a specific check with a broader allow-list.

## Code style

- Match the surrounding Rust or TypeScript style.
- Run `cargo fmt --all` for Rust changes.
- Add comments only where the security property is not obvious.

## Tests

- Add a regression test in the nearest existing test module.
- For Rust host code, prefer a unit test that exercises the boundary directly.
- For desktop commands, add the test to the existing `source_tests` or
  `log_export_tests` module as appropriate.
- Run `cargo test --workspace --locked` and the desktop test suite before
  proposing the patch.

## Branch and commit message

- Base the patch on `main`.
- Use a subject such as `security: reject ...` or
  `fix(plugin-audit): ...`.
- State the finding ID, the behavior change, and the test that covers it in the
  commit body.
