Hexmake is set up as a standard Rust crate, so all of
the Cargo commands for a Rust crate will work. That means
that it does not use itself as its own build system.

# Setting up for development

Development is supported on OS/X, Linux, and other
Unix-like systems. If you are developing on Windows,
consider using the Windows System for Linux (WSL)
for working with this repository.

Install Rust using
[the instructions on the Rust web site][rust-install].

[rust-install]: https://rust-lang.org/tools/install/

Edit the code using any Rust tooling that you like.
I use the VS Code IDE with Rust-analyzer, with Claude Code.

To run the tests, make sure that a `cc` command is on
your PATH and behaves like a C compiler. Some of
the integration tests compile .c files and run them.

# Common tasks

There are scripts in the top-level directory that
have the right command for some common tasks:

* [`install`](../../install).
  Build Hexmake and install it on your PATH.
* [`test`](../../test).
  Build Hexmake and run its test suite.
