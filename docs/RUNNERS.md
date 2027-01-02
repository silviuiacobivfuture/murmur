# Own computers for builds and tests

murmur can build and test on its own computers in place of GitHub's. macOS stays on GitHub.

## Which computer does what

| Variable | Used for | System |
|---|---|---|
| `RUNNER_LINUX_X64` | Lint, tests and installer on Linux x86_64 | Ubuntu 24.04 |
| `RUNNER_LINUX_ARM64` | Tests on Linux arm64 | Ubuntu 24.04 |
| `RUNNER_WINDOWS_X64` | Lint, tests, installer and release build on Windows | Windows Server 2025 |
| `RUNNER_BUILD_LINUX_X64` | Release build for Linux x86_64 | Ubuntu 22.04 |
| `RUNNER_BUILD_LINUX_ARM64` | Release build for Linux arm64 | Ubuntu 22.04 |

The value of a variable is the label of the computer. If a variable is not set, GitHub's computers do that work. You can thus add one computer at a time.

The release build for Linux needs Ubuntu 22.04. A program that is built on a newer system does not start on an older one.

## Add a computer

1. On GitHub, open the repository, then **Settings**, **Actions**, **Runners**, **New self-hosted runner**. Follow the commands there on the new computer. Give it a label of its own, for example `murmur-linux`.
2. Install what the jobs expect: `git`, `curl`, `rustup`, a C compiler, `cmake`, `jq`, `gh`, and Node.js. On Linux, the user of the runner must be able to use `sudo apt-get` without a password.
3. On GitHub, open **Settings**, **Secrets and variables**, **Actions**, **Variables**. Add the variable from the table, with the label as its value.

To go back to GitHub's computers, delete the variable.

## Keep them safe

- The repository is public. Jobs of pull requests always run on GitHub's computers, because a stranger can write their code. Do not change this.
- In **Settings**, **Actions**, **General**, choose "Require approval for all external contributors". A pull request can change a workflow, and only your approval then stops it.
- Use a computer, or a virtual machine, that does nothing else. Keep no private files or keys on it, and give it no way into your other computers.
- Start each job from a clean state if you can, with the option `--ephemeral` of the runner.
- The signature of a release is made on GitHub's computers only. The key never gets to an own computer.
