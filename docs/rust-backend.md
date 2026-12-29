# Rust backend

## Project inventory

The [registry](../crates/agentbase-backend/src/registry.rs) declares independent capabilities. The [matrix](integrations.md) covers the combined application. Legacy Fastify operations retain their existing ownership. The Rust project scanner is read-only.

A [workspace](../crates/agentbase-backend/src/model.rs) has a canonical project identity and an optional worktree identity. A local .git directory with a regular HEAD file is a filesystem observation. Project discovery does not infer branches or follow linked worktree pointers into another directory. Different discovered project paths are separate workspaces, including linked checkouts until a verified relationship is available.

- Project, worktree, resource, revision and session IDs use separate domains and length-delimited inputs. A resource uses its workspace and canonical relative source path. Its revision also includes the bytes of SKILL.md. Assets and scripts are reported by directory presence only. Content in those directories does not change that revision.
- A session identity requires a runtime ID, workspace and native session ID. The parent field is optional. Discovering a skill never creates a session. Each consumer has a preferred visible path. A shared path alone leaves configuration, installation and active session unknown.
- The legacy project ID remains the UI lookup key. Worker identities are local to this machine and path layout. IDs do not grant access. A move changes path identity. Hashes of low-entropy inputs can still be sensitive.

## Compatibility

Build the app and run `npm run verify:parity`. The [comparison](../scripts/test-inventory.mjs) sends identical projects to the compiled scanners and compares integration ID, preferred visible bundle path and presence of scripts, assets and references. The Linux fixture has 42 per-agent rows for 10 physical skill files. Two invalid metadata files and a dangling link produce gaps. The registry is independently compared with the observed legacy capabilities, including project root precedence. Regenerate the matrix from those verified declarations with `node scripts/test-inventory.mjs --rust --write`.

Intentional differences from the TypeScript scanner follow.

- The [Rust adapter](../crates/agentbase-backend/src/inventory.rs) emits one record per canonical source, an ordered consumer list, an observation time in Unix milliseconds and explicit gaps. It excludes global resources, plugin caches, body text, descriptions and arbitrary frontmatter. The original detail pages still load their existing content.
- The scanner accepts ordinary Markdown and supported YAML or JSON maps with closing delimiters. Invalid encodings, executable or unsupported metadata, symlinked SKILL.md files and oversized inputs are excluded. Auxiliary directory flags require real directories. Aliases to bundles under known skill roots in the same project are allowed. External links, broken links, cycles and paths that cannot be represented unambiguously are reported. Hard links are distinct by path.
- Directory depth follows the legacy depth-5 walk. DeepSeek Harness only consumes immediate bundles. When aliases compete, a native path wins over a shared path, followed by lexical ordering. Scans are bounded to 1 MiB per file, 10,000 directory entries, 1,000 physical bundles and 100 gaps. Truncation indicates incomplete evidence. A scan is a series of observations, without an atomic snapshot of the whole filesystem.
- The [Unix reader](../crates/agentbase-backend/src/local.rs) opens canonical file paths component by component without following links. The non-Unix read fallback and Windows casing, junctions and path normalization are unverified.
