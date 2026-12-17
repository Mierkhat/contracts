# Third-party notices

The root MIT license applies to Mierkhat-authored code. Dependencies retain their own copyright and license terms. Exact dependency versions are recorded in package manifests and lockfiles; installing dependencies does not relicense them.

Mierkhat interacts with independently licensed protocols. The pinned DeFindex source uses GPL-3.0; the pinned Soroswap source uses Apache-2.0. The contracts builder fetches those repositories separately and retains their license files. Their source and built WASM artifacts are not redistributed in this repository. Consult their original terms when distributing upstream code or binaries.

## Rebuilt upstream WASM notice coverage

Each executable built by [scripts/build-upstream.py](scripts/build-upstream.py) and pinned in [evidence/upstream-reproducible.json](evidence/upstream-reproducible.json) maps to the following upstream provenance and license:

| Built Executable | Upstream Repository | Pinned Commit | License |
| :--- | :--- | :--- | :--- |
| `soroswap_token.wasm` | `https://github.com/soroswap/core.git` | `6eade008ee6794075ad941609e0fef0d1124d3eb` | Apache-2.0 |
| `soroswap_pair.wasm` | `https://github.com/soroswap/core.git` | `6eade008ee6794075ad941609e0fef0d1124d3eb` | Apache-2.0 |
| `soroswap_factory.wasm` | `https://github.com/soroswap/core.git` | `6eade008ee6794075ad941609e0fef0d1124d3eb` | Apache-2.0 |
| `soroswap_router.wasm` | `https://github.com/soroswap/core.git` | `6eade008ee6794075ad941609e0fef0d1124d3eb` | Apache-2.0 |
| `defindex_vault.wasm` | `https://github.com/paltalabs/defindex.git` | `a0fcabfae38f1c7b0c9c2f10ff51d225f8edc2f1` | GPL-3.0 |

When updating any pin in [scripts/build-upstream.py](scripts/build-upstream.py) or [evidence/upstream-reproducible.json](evidence/upstream-reproducible.json):
1. Inspect the upstream `LICENSE` and `Cargo.toml` license metadata at the new commit.
2. Update the table above with the new repository, commit SHA, and verified license.
3. Re-run `python3 scripts/build-upstream.py` and `python3 scripts/verify-artifacts.py` so notice coverage matches `artifacts/upstream-build.json`.

Stellar SDKs and tooling, React, Fastify and other dependencies retain their package notices. Generated Mierkhat ABI bindings describe this project's own guard interface. Mierkhat names and logos identify the project; the code license does not grant trademark rights.
