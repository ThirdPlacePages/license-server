# API, CLI and worker lens

Apply `principles.md` first.

## A. Authentication and authorization
- **A1** Every route is authenticated, or public on purpose because the specification or a recorded decision makes it public. An unintended anonymous route is **Critical**.
- **A2** Authorization is per resource and server-side: a caller reaches only the licences and publications it may. Identity comes from authentication, never from a path, query or body value. **Critical**.
- **A3** Operator and content-provider operations are separate from the endpoints reading apps call. **High**.

## B. Input and errors
- **B1** Body size limits, timeouts and validation at the boundary. Endpoints an anonymous caller can hammer or guess against are rate limited. **Medium**.
- **B2** Status codes and error bodies follow the specification where it defines them, otherwise one structured format. No internal details, SQL, paths or secrets. **High**.
- **B3** A resource whose existence is private answers as if it does not exist, unless the specification says otherwise.

## C. Contract
- **C1** The OpenAPI snapshot is regenerated and matches, and naming matches neighbouring endpoints and commands.

## D. Thin apps
- **D1** The API, CLI and worker hold no business logic: the same operation calls the same service from each. **Medium**.
- **D2** The CLI takes secrets from a file, the environment or standard input, not only from arguments. Errors go to standard error with a non-zero exit code.
- **D3** Configuration is validated at start and fails closed, with no insecure default. **High**.

## E. Operations
- **E1** Background work is idempotent and safe to retry, and a shutdown or dropped request leaves no half-done work. **High**.
- **E2** Health and readiness reflect what the process needs to serve.

## F. Tests
- **F1** Each endpoint has tests for an unauthenticated caller, the wrong caller, invalid input and an invalid state, where each applies.
