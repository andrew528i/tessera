# Security

Tessera guards passwords, so security reports get priority over everything else.

Please report a vulnerability privately through [GitHub's private vulnerability reporting](https://github.com/andrew528i/tessera/security/advisories/new), not in a public issue. Describe what an attacker needs, what they get, and how to reproduce it. You will hear back within a few days, and a fix comes before any public write-up.

In scope: the Rust core, the sync protocol and pairing, the daemon and its socket, the command line, the Android app and Tessera Desktop. Weaknesses that need an already compromised and unlocked device are out of scope, as the security model in [docs/security.md](docs/security.md) explains.
