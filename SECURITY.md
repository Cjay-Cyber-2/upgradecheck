# Security Policy

## Supported versions

Fixes are made on the default branch.

## Reporting a vulnerability

Do not open a public issue with the details. Use **Report a vulnerability** on the
[Security tab](https://github.com/Cjay-Cyber-2/upgradecheck/security) of the repository.
If that button is not available, open an issue that only asks
[@Cjay-Cyber-2](https://github.com/Cjay-Cyber-2) for a private channel.

Include the impact, steps to reproduce against local files or testnet, and the
commit you used.

## Scope

- Upgradecheck reads Wasm from local files or from an RPC URL that you configure.
- It needs no private keys.
- RPC error messages show only the scheme and host of the URL.
- Output of `upgradecheck migrate` is a starting point to review and test.
- A `compatible` verdict covers the compared type definitions. It is not an audit.
