# @req markers and test locations per profile

The marker is a comment; the trace tool reads `@req <ID>[, <ID>...]` from
any file with a code extension in the profile's code and test directories
(`trace_code`, `trace_tests` in `profiles/<name>/profile.toml`).

| Profile | Marker | Tests | Framework |
| --- | --- | --- | --- |
| python | `# @req FR-001` | `tests/unit/test_*.py`, `tests/acceptance/` | pytest |
| java | `// @req FR-001` above the test method | `src/test/java/...` | JUnit 6 (Jupiter) |
| csharp | `// @req FR-001` above the `[Fact]` | `tests/<Project>.Tests/` | xUnit v3 |
| cpp | `// @req FR-001` above the `TEST(...)` | `tests/*.cpp` | GoogleTest via CTest |
| web | `// @req FR-001` above the `it(...)` | `tests/*.test.js` | Vitest (jsdom for DOM tests) |
| rust-ts | `// @req FR-001` above `#[test]` or `it(...)` | `server/tests/*.rs`, `client/tests/*.test.ts` | cargo test, Vitest |

Tips:

- pytest: parametrize for several examples of one criterion.
- Keep one behaviour per test; the test name is the documentation.
- Test data lives next to the tests (`tests/data/`), never in `src/`.
- Call the code in-process (e.g. `main([...])` with pytest's `capsys`)
  rather than through a subprocess: subprocess runs are not counted by
  coverage and are slower.
