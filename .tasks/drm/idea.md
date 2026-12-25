# Project Plan: LCP-RS
## Independent, modular Rust implementation of Readium LCP

**Project type:** Greenfield implementation / clean-room rewrite  
**Primary language:** Rust  
**Reference implementation:** https://github.com/readium/readium-lcp-server  
**Additional reference:** https://github.com/edrlab/lcp-server  
**Primary objective:** Build a modular, reusable Rust implementation of Readium LCP, with legacy interoperability and a roadmap towards post-quantum cryptography.

---

For this tasks. There is no need for task-prepare. We can go straight to task-propose.

# 1. Project vision

Build a production-quality Rust implementation of the Readium License Content Protection (LCP) ecosystem.

The implementation should be designed as a collection of reusable Rust libraries, with thin application interfaces built on top.

The core must not be coupled to a particular database, HTTP framework, CLI or deployment model.

The same underlying functionality should be usable through:

- An embeddable Rust library.
- A command-line application.
- An HTTP API server.
- A background worker.
- Potentially other language bindings in the future.

The project has three primary goals:

1. **Interoperability:** Support existing Readium LCP clients and publications.
2. **Modularity:** Provide reusable libraries with clean, independently testable responsibilities.
3. **Cryptographic agility:** Support the existing LCP cryptographic profile while establishing an architecture for future post-quantum cryptography.

This is a new implementation, not a mechanical translation of the Go source.

# 2. Important development principles

## 2.1 Clean-room implementation

Use published specifications, publicly available protocol documentation and independently designed tests as the primary implementation sources.

The existing Go implementations are reference systems for understanding behaviour and testing interoperability.

Do not translate Go source code line by line or copy implementation-specific code into Rust.

Before implementation begins:

- Identify the applicable LCP and LSD specifications.
- Identify protocol versions and supported profiles.
- Document the relevant public interfaces.
- Document compatibility requirements.
- Identify specification ambiguities.
- Create an implementation provenance document.

Record specification references and design decisions for every major protocol feature.

The repository licences should be reviewed before using any source code or implementation-specific material.

## 2.2 Correctness before features

The implementation must prioritise:

1. Protocol correctness.
2. Existing client compatibility.
3. Cryptographic correctness.
4. Security.
5. Testability.
6. Performance.
7. Developer experience.

Do not sacrifice interoperability to achieve a cleaner internal API.

## 2.3 Avoid premature abstraction

Use modular crates and well-defined boundaries.

However, do not introduce traits, generic types or configuration layers without a concrete reason.

Prefer simple domain models and explicit interfaces.

## 2.4 No invented protocol behaviour

When the specifications are unclear:

- Research the relevant documentation.
- Identify existing interoperability expectations.
- Document the uncertainty.
- Create a decision record.
- Ask for human input when the decision materially affects compatibility or security.

Do not silently invent protocol extensions.

# 3. Target architecture

Use a Cargo workspace.

Proposed structure:

```text
lcp-rs/
├── Cargo.toml
├── rust-toolchain.toml
├── README.md
├── LICENSE
│
├── crates/
│   ├── lcp-core/
│   ├── lcp-protocol/
│   ├── lcp-license/
│   ├── lcp-status/
│   ├── lcp-crypto/
│   ├── lcp-crypto-providers/
│   ├── lcp-publication/
│   ├── lcp-publication-epub/
│   ├── lcp-publication-pdf/
│   ├── lcp-storage/
│   ├── lcp-db/
│   └── lcp-server/
│
├── apps/
│   ├── lcp-cli/
│   ├── lcp-api/
│   └── lcp-worker/
│
├── tests/
│   ├── interoperability/
│   ├── compatibility/
│   ├── security/
│   └── fixtures/
│
├── docs/
│   ├── architecture/
│   ├── specifications/
│   ├── cryptography/
│   ├── decisions/
│   ├── implementation/
│   └── security/
│
└── examples/
```

This is a proposed starting structure, not a requirement to create every crate immediately.

The agent should validate the boundaries during the architecture phase and recommend changes where appropriate.

## 3.1 Core responsibilities

| Crate | Responsibility |
|---|---|
| `lcp-core` | Domain types, shared errors and foundational interfaces |
| `lcp-protocol` | LCP/LSD serialisation, parsing and validation |
| `lcp-license` | Licence generation and lifecycle |
| `lcp-status` | License Status Document functionality |
| `lcp-crypto` | Cryptographic abstractions and profile definitions |
| `lcp-crypto-providers` | Concrete cryptographic implementations |
| `lcp-publication` | Publication processing abstractions |
| `lcp-publication-epub` | EPUB processing and encryption |
| `lcp-publication-pdf` | PDF processing and encryption |
| `lcp-storage` | Storage interfaces |
| `lcp-db` | Database-backed storage implementations |
| `lcp-server` | Application services and orchestration |

Application interfaces:

| Application | Responsibility |
|---|---|
| `lcp-cli` | Command-line operations |
| `lcp-api` | HTTP API |
| `lcp-worker` | Background operations |

## 3.2 Architectural boundaries

The following dependencies should be avoided:

- Core domain crates must not depend on Axum.
- Core domain crates must not depend on SQLx.
- Protocol crates must not depend on PostgreSQL.
- Cryptographic abstractions must not depend on HTTP.
- Publication processing must not require a running server.
- The CLI and API must not independently implement business logic.

Infrastructure should be injected through explicit interfaces.

Keep synchronous domain operations synchronous where practical. Introduce asynchronous operations at I/O boundaries.

# 4. Cryptographic strategy

Cryptographic agility is a first-class architectural requirement.

The initial release must prioritise compatibility with existing Readium LCP clients.

Post-quantum cryptography should be developed as a separate, explicitly versioned capability.

## 4.1 Legacy compatibility

Research and implement the existing LCP cryptographic profile.

The research phase must establish:

- Content encryption algorithms.
- User key derivation.
- Licence signing algorithms.
- Key formats.
- Certificate handling.
- Encryption profile identifiers.
- Signature verification requirements.
- Exact wire-format expectations.

Do not assume the previous implementation's algorithm descriptions are exhaustive.

## 4.2 Post-quantum roadmap

Investigate:

- ML-KEM (FIPS 203).
- ML-DSA (FIPS 204).
- Hybrid classical/post-quantum signatures.
- Hybrid key establishment.
- Long-term key management.
- Cryptographic algorithm versioning.

Important distinctions:

- ML-KEM is a key encapsulation mechanism, not a digital signature algorithm.
- ML-DSA provides digital signatures.
- Neither should be presented as a drop-in replacement for existing LCP algorithms.
- Existing reader compatibility must be preserved independently.

PQC profiles must initially be experimental and disabled by default.

## 4.3 Cryptographic implementation requirements

- Never implement cryptographic primitives manually.
- Use maintained, well-reviewed implementations.
- Evaluate dependency maturity, audit history and security advisories.
- Document the threat model.
- Define key rotation and revocation behaviour.
- Avoid exposing secret key material through debugging or logging.
- Zeroise sensitive memory where appropriate and practical.
- Use constant-time implementations where applicable.
- Include negative and adversarial test cases.

Require human review for cryptographic design decisions.

# 5. Implementation phases

Work through these phases sequentially.

Do not begin a subsequent phase until the current phase has produced its required deliverables and acceptance criteria have been reviewed.

## Phase 0 — Research and specification analysis

**Objective:** Understand the complete LCP ecosystem before writing production code.

Research:

1. Original Readium LCP server.
2. Current EDRLab LCP server.
3. LCP specification.
4. LSD specification.
5. EPUB encryption requirements.
6. PDF protection requirements.
7. Existing client interoperability requirements.
8. Certification and compliance requirements.

Produce:

- `docs/specifications/lcp-analysis.md`
- `docs/specifications/lsd-analysis.md`
- `docs/specifications/cryptography-analysis.md`
- `docs/specifications/publication-analysis.md`
- `docs/architecture/architecture-proposal.md`
- `docs/implementation/feature-matrix.md`
- `docs/implementation/compatibility-matrix.md`
- `docs/implementation/provenance.md`

The feature matrix must distinguish:

- Required protocol features.
- Optional protocol features.
- Existing server functionality.
- Proposed extensions.
- Out-of-scope functionality.

The compatibility matrix must identify which features can be verified against existing clients.

**Acceptance criteria:**

- No major protocol functionality remains unexplored.
- Existing implementation behaviour has been mapped to public protocol requirements.
- Architecture and crate boundaries have been proposed.
- Major technical uncertainties have been identified.
- Human review of the architecture is requested.

Do not start implementing the server in this phase.

## Phase 1 — Workspace and foundational libraries

**Objective:** Establish the Rust project and its fundamental domain architecture.

Tasks:

- Initialise the Cargo workspace.
- Configure formatting and linting.
- Establish workspace dependency management.
- Configure CI.
- Establish error handling conventions.
- Establish logging and tracing.
- Implement foundational domain types.
- Implement protocol parsing and serialisation foundations.
- Implement shared validation mechanisms.
- Add documentation conventions.

Requirements:

- `cargo fmt --check`
- `cargo clippy`
- `cargo test`
- Unit tests alongside their production code.
- Integration tests in the relevant integration test directories.

**Acceptance criteria:**

- Workspace builds cleanly.
- All foundational types have tests.
- No application-specific dependencies leak into core crates.
- Public APIs are documented.
- CI runs successfully.

## Phase 2 — Legacy cryptography and publication processing

**Objective:** Produce publications compatible with existing LCP readers.

Start with EPUB.

Tasks:

- Implement legacy cryptographic provider.
- Implement key derivation.
- Implement content encryption.
- Implement publication encryption.
- Implement EPUB metadata and encryption metadata handling.
- Implement package generation.
- Implement integrity validation.
- Implement decryption and verification for test purposes.

PDF support should follow the EPUB implementation and should be treated as a separate technical workstream.

**Acceptance criteria:**

- A valid EPUB can be processed.
- Encrypted publications pass independent validation.
- Existing compatible readers can open the publication using a valid licence.
- Test fixtures cover normal and malformed inputs.
- Encryption and decryption round-trip tests pass.
- Existing protocol behaviour is preserved.

Do not introduce custom PQC formats at this stage.

## Phase 3 — Licensing engine

**Objective:** Implement LCP licence generation and validation.

Tasks:

- Implement licence domain models.
- Implement licence serialisation.
- Implement licence generation.
- Implement signature generation and verification.
- Implement user key handling.
- Implement certificate handling.
- Implement licence validation.
- Implement licence lifecycle operations.
- Implement appropriate persistence interfaces.

**Acceptance criteria:**

- Licences are structurally valid.
- Signatures can be independently verified.
- Generated licences are accepted by compatible readers.
- Existing compatible licences can be parsed and validated.
- Invalid licences are rejected safely.
- Sensitive information is not logged.

## Phase 4 — LSD and status functionality

**Objective:** Implement the License Status Document ecosystem.

Tasks:

- Implement LSD models.
- Implement device registration.
- Implement status document generation.
- Implement loan renewal.
- Implement loan return.
- Implement licence revocation.
- Implement status persistence.
- Implement appropriate lifecycle validation.

**Acceptance criteria:**

- Complete documented LSD lifecycle is supported.
- Existing compatible readers can interact with the implementation.
- Invalid state transitions are rejected.
- Persistence survives application restarts.
- Concurrent operations are handled safely.

## Phase 5 — Infrastructure and application interfaces

**Objective:** Make the implementation usable independently and as a service.

Implement:

### Storage

- PostgreSQL implementation.
- SQLite implementation.
- Migration support.
- Transaction boundaries.
- Concurrency handling.

### CLI

Initial commands:

```bash
lcp encrypt
lcp inspect
lcp verify
lcp license create
lcp license inspect
lcp server
```

### HTTP API

Implement the API endpoints required by the LCP and LSD specifications.

Requirements:

- OpenAPI documentation.
- Authentication and authorisation.
- Structured error responses.
- Request validation.
- Rate limiting where appropriate.
- Health and readiness endpoints.
- Configuration through environment variables and configuration files.

### Background worker

Support operations that are appropriate to asynchronous execution.

**Acceptance criteria:**

- The same core functionality works through CLI and API.
- No duplicated business logic.
- PostgreSQL and SQLite implementations pass their respective integration tests.
- API documentation is generated.
- A complete local development setup is documented.

## Phase 6 — Post-quantum cryptography

**Objective:** Introduce experimental PQC capabilities without compromising existing compatibility.

Tasks:

- Finalise cryptographic profile abstraction.
- Evaluate Rust PQC libraries.
- Implement ML-KEM support where applicable.
- Implement ML-DSA signing and verification.
- Investigate hybrid signatures.
- Investigate hybrid key establishment.
- Define versioned profile identifiers.
- Document interoperability limitations.
- Implement cryptographic migration tests.

**Acceptance criteria:**

- PQC operations use established implementations.
- No custom cryptographic primitives.
- Profile versioning is explicit.
- Legacy LCP remains fully functional.
- PQC support cannot accidentally be enabled for incompatible readers.
- Security review is completed before production use.

## Phase 7 — Production hardening

**Objective:** Prepare the implementation for production use.

Tasks:

- Security audit.
- Dependency audit.
- Fuzz testing.
- Malformed-input testing.
- Concurrency testing.
- Performance testing.
- Database recovery testing.
- Key rotation testing.
- Operational documentation.
- Backup and restore documentation.
- Interoperability testing.
- Certification preparation.

Investigate the official EDRLab compliance and certification process.

**Acceptance criteria:**

- All required tests pass.
- No unresolved critical or high-severity security findings.
- Interoperability matrix is complete.
- Deployment and recovery procedures are documented.
- Certification requirements are understood.

# 6. Testing strategy

Testing is a core development activity, not a final phase.

Use several testing layers.

## Unit tests

Test domain behaviour, validation, cryptographic interfaces and serialization.

## Integration tests

Test interactions between:

- Licensing and cryptography.
- Licensing and storage.
- Publication processing and encryption.
- LSD and persistence.
- HTTP API and application services.

## Interoperability tests

Build automated tests comparing the Rust implementation with existing Readium implementations.

Important scenarios:

1. Existing implementation encrypts EPUB; Rust validates the result.
2. Rust encrypts EPUB; existing implementation validates the result.
3. Rust-generated licence is accepted by an existing reader.
4. Existing licence can be parsed by Rust.
5. LSD lifecycle operations work with existing compatible clients.

## Security tests

Include:

- Invalid signatures.
- Corrupt encrypted content.
- Malformed JSON and XML.
- Invalid ZIP archives.
- Malformed EPUB files.
- Unexpected metadata.
- Key handling failures.
- Expired and revoked licences.
- Concurrent lifecycle operations.
- Fuzz testing of parsers.

Never treat a successful round-trip test as proof of cryptographic security.

# 7. Recommended Rust ecosystem

Investigate these technologies before selecting final dependencies.

| Area | Candidate |
|---|---|
| Async runtime | Tokio |
| HTTP | Axum |
| Database | SQLx |
| Serialization | Serde |
| XML | quick-xml |
| CLI | clap |
| ZIP | zip |
| OpenAPI | utoipa |
| Logging | tracing |
| Testing | cargo-nextest |
| Cryptography | RustCrypto and maintained audited implementations |

Do not add dependencies without evaluating maintenance, licensing, security and suitability.

Avoid unnecessary framework dependencies in reusable libraries.

# 8. Coding standards

Follow these conventions:

- Prefer explicit, readable Rust.
- Avoid unnecessary macros.
- Avoid excessive trait abstraction.
- Prefer composition over inheritance-style patterns.
- Keep public APIs small.
- Use typed errors.
- Avoid panics in production code paths.
- Avoid `unwrap()` and `expect()` in production code.
- Document public APIs.
- Keep functions focused.
- Do not silently discard errors.
- Do not log secrets or sensitive user data.
- Use feature flags for optional functionality.
- Maintain backwards compatibility within published crate versions where practical.

All code must be formatted and pass Clippy.

Every new feature must include tests.

# 9. Agent workflow

The coding agent should work in small, reviewable increments.

For each task:

1. Inspect the existing project state.
2. Identify relevant specifications and architecture decisions.
3. Explain the proposed implementation.
4. Implement the smallest complete unit of functionality.
5. Add tests.
6. Run relevant checks.
7. Review changes for security and architectural consistency.
8. Document any important decisions.
9. Summarise the work and remaining issues.

Do not implement several unrelated features in one large change.

Maintain:

- `ROADMAP.md`
- `IMPLEMENTATION_STATUS.md`
- `DECISIONS.md`
- `SECURITY.md`
- `CONTRIBUTING.md`

Update implementation status as work progresses.

If a task exposes a major architectural issue, stop and document it rather than silently working around it.

Do not claim protocol compatibility without a corresponding test.

Do not claim production-ready cryptography without an appropriate security review.

# 10. Initial scope boundaries

The first production-compatible release should focus on:

- Existing LCP functionality.
- EPUB support.
- Licence generation and validation.
- LSD functionality.
- PostgreSQL storage.
- HTTP API.
- CLI.
- Existing Readium client interoperability.

Defer:

- PDF support if it significantly delays the first release.
- Language bindings.
- GUI administration.
- Multi-tenant management.
- Custom PQC licence formats.
- Experimental cryptographic profiles in production.
- Additional database backends if they delay the initial release.

The architecture should permit these features later without requiring a redesign.

# 11. First assignment to the coding agent

Do not implement the complete project.

Your immediate assignment is Phase 0: research and architecture.

Start by inspecting the target repositories and identifying the authoritative LCP/LSD specifications.

Produce the research documents and architecture proposal.

Pay particular attention to:

1. The differences between the original and current EDRLab implementations.
2. The actual cryptographic requirements of the existing LCP protocol.
3. The extent to which the published specifications permit alternative algorithms.
4. What existing readers actually support.
5. The scope of the official certification process.
6. Which components can be reused independently.
7. The practical feasibility of a clean-room Rust implementation.

At the end, provide:

- A proposed Cargo workspace.
- A dependency graph.
- A protocol feature matrix.
- A compatibility matrix.
- A cryptographic architecture proposal.
- A risk register.
- A realistic revised implementation estimate.
- A list of decisions requiring human approval.

**Stop after completing Phase 0 and request review before beginning implementation.**

The goal is to establish a technically defensible foundation before committing to the full implementation.
