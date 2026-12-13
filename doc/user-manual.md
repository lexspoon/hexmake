# Hexmake

Hexmake is a modern Make-like tool designed by [Lex Spoon][lex-spoon]. It improves on classic
Make in a few ways:

* It uses content-based caching rather than time stamps. A cached artifact will
  only be used if it has the same input files, the same list of command lines,
  and the same environment variables.
* Build outputs are cached in a side directory and can be pulled from further back
  in time than the most immediate build. For example, if you run a build,
  change a file, build again, and then revert your change, then the next build will
  all go to the cache. Likewise, if you change Git branches, build, and then change
  back, you will not have to rebuild anything back on your main branch.
* Build commands are run in a sandbox rather than directly in the source checkout.
  That way, if your command depends on something you did not declare, the build
  will fail.

[lex-spoon]: https://www.lexspoon.org/

The tool is generally minimal. It does one job well---dependency-driven builds
with caching---and then tries to stay out of your way. Some of the most
aggravating experiences can be from attempting to modify a build tool that has
bad assumptions. Hexmake tries to avoid that by only including simple, generic
functionality that should work for any tools you want to use.

There are examples in the `examples` directory that you can start from.

## Installation

The easiest way to install Hexmake is via the `cargo` tool from Rust. The
[official installation instructions][install-rust] provide a `curl` command you
can use to install it. The tools will be placed in `~/.cargo/bin`.

[install-rust]: https://rust-lang.org/tools/install/

Then, run `cargo install hexmake` to build and install the latest version.

You can also build from source by checking out this Git repository. Run
`./scripts/install` to build and install Hexmake from a local checkout.

## Quick start

Here is a simple example for building a small C program.
Feel free to try it yourself to get a feel for how it all works.

You need to make a file named `Hexmake` that has the build instructions for the
project. Here is a basic one:
```json
{
  "env": [
    "PATH"
  ],
  "rules": [
    {
      "name": "lib.o",
      "inputs": [
        "lib.c",
        "lib.h"
      ],
      "outputs": [
        "out/lib.o"
      ],
      "commands": [
        "gcc -o out/lib.o -c lib.c"
      ]
    },
    {
      "name": "main.o",
      "inputs": [
        "lib.h",
        "main.c"
      ],
      "outputs": [
        "out/main.o"
      ],
      "commands": [
        "gcc -o out/main.o -c main.c"
      ]
    },
    {
      "name": "main",
      "inputs": [
        "out/lib.o",
        "out/main.o"
      ],
      "outputs": [
        "out/main"
      ],
      "commands": [
        "gcc -o out/main out/lib.o out/main.o",
        "chmod 755 out/main"
      ]
    }
  ]
}
```

The `env` field lists the environment variables your commands may use. Anything
not listed here will be filtered out so that builds are more repeatable.

The `rules` field has three rules in it. From the top to the bottom:

* The rule named `lib.o` takes `lib.c` and `lib.h` as input, and it generates a
  file `out/lib.o` as output.
* The rule named `main.o` does the same thing, but for `main.c`.
* The rule `main` takes the previous two outputs and links them into `out/main`.

Save that file as `Hexmake`, and create the three input files.
* `lib.h`:
  ```c
  int sum(int a, int b);
  ```
* `lib.c`:
  ```c
  #include "lib.h"

  int sum(int a, int b)
  {
    return a+b;
  }
  ```
* `main.c`
  ```c
  #include "lib.h"

  #include <stdio.h>
  #include <stdlib.h>

  int main(int argc, char **argv)
  {
    if (argc != 3)
      {
        printf("Usage: sum a b\n");
        return 2;
      }


    int a = atoi(argv[1]);
    int b = atoi(argv[2]);
    int answer = sum(a, b);

    printf("Sum: %d\n", answer);

    return 0;
  }
  ```

You can now build the program by running `hexmake main`.

Experiment with different changes to the input files and/or the Hexmake file
yourself. For example, if you change `lib.c` and rebuild, the tool will reuse
its build of `main.o`. If you change `lib.h`, it will rebuild everything. If you
change a command line in the `Hexmake` file, it will rebuild that rule even if
its input files have not changed.

Touching a file will, by itself, not cause a rebuild. The timestamps are
irrelevant for Hexmake.

## Hexmake invocation
The invocation of Hexmake looks like this:
```
hexmake target...
```

The command will read the Hexmake file and
then attempt to build the given list of targets.

At least one target must be supplied.

A target can be in one of three forms:

* It can be an output file, in which case it must start with `out/`.
  Hexmake builds the rule that produces that file.
* It can be the name of any rule in the Hexmake file.
* It can be a prefix of rule names. A prefix `test` selects every rule
  whose name starts with `test/`, such as `test/unit` and
  `test/slow/integration`. This makes it easy to build a group of
  related rules, such as all of the tests.

If a target is both the name of a rule and a prefix of other rules,
Hexmake builds only the rule with that exact name. For example, if there
are rules `lint` and `lint/extra`, then `hexmake lint` builds just `lint`.

## Progress output
Hexmake reports its progress on standard error. The `--progress` option
chooses how:

* `auto`, the default. `live` if standard error is a terminal and `TERM`
  is set to something other than `dumb`; otherwise `plain`.
* `plain`. Print each command as it starts, then the command again with
  how long it took, followed by its output, when it finishes.
* `quiet`. Print nothing unless an error occurs. `-q` or `--quiet` is
  the same as `--progress=quiet`.
* `live`. Like `plain`, but instead of printing each command as it starts,
  show status lines at the bottom of the terminal: one line for each rule
  that is running, and a line counting how many rules are done. The status
  lines are erased when the build finishes.
* `live-quiet`. Show only the status lines, plus any errors.

If `--progress` is not given, Hexmake uses the `HEXMAKE_PROGRESS`
environment variable, if it is set, and otherwise `auto`. For example,
`export HEXMAKE_PROGRESS=live-quiet` in a shell profile makes that the
usual mode. The command line always wins: `-q` and `--progress` override
`HEXMAKE_PROGRESS`.

In every mode, a command that fails is printed along with its output.
After the first failure, the output of commands that succeed is left out,
so that the error is easy to find.

## Exit codes
Hexmake returns the following exit codes:

* 0\. The command ran successfully.
* 1\. The build failed, because a build command failed or an I/O error
  occurred.
* 2\. The invocation was wrong in some way, e.g. a bad command-line
  argument, a target that matches no output, rule, or prefix, a bad value
  in the `HEXMAKE_PROGRESS` environment variable, or a Hexmake file that
  is missing, cannot be parsed, or is invalid.
* 101\. Hexmake itself failed with an internal error.
* 130\. The build was interrupted with Control-C.

## Concepts

Hexmake is an [artifact-based build tool][artifact-based].
Hexmake consumes and builds
**artifacts**, where artifacts can be either supplied from source code
or build from the tool itself.

The first kind of artifact is a **source tree**.
These are checked into your source code as a file or as a directory tree.
You refer to them using a relative path from the root of the repository to the
file or directory that is the root of the tree. Every file underneath the specified
path will be included as part of the tree.

The other kind of artifact is an **output artifact**. This is
a single file that is produced by a build rule.

Outputs always go into a directory named `out`, and source trees
are always located outside of `out`. This strict segregation is important
Hexmake to maintain an accurate build cache for you. It needs to know
that build commands always map input files to output files and never
go backward to update the input files.

Build artifacts are combined together via **rules**. A rule has
the following components:

* A list of input artifacts. These artifacts can be both source
  trees and the outputs of other build rules.
* A list of outputs. These must all start with `out/`, and they
  must all be an individual file.
* A list of commands. These are shell-script commands and will
  be run in the order that they are listed.
* A name. The name of a rule is used as a short-hand for
  specifying requests to the tool as well as for the tool
  to give feedback to the user.


## Hexmake file reference

A `Hexmake` file is a JSON file that matches
the following TypeScript types.

```typescript
type HexmakeFile = {
  env?: string[]
  rules: Rule[]
}

type Rule = {
  name: RuleName
  outputs: OutputArtifact[]
  inputs: Artifact[]
  commands: string
}

type RuleName = string
type Artifact = OutputArtifact | SourceTree
type OutputArtifact = string
type SourceTree = string
```

### Artifact

```typescript
type Artifact = OutputArtifact | SourceTree
```

An Artifact is either an OutputArtifact or a SourceTree.
These are the two kinds of permissible inputs to
a build rule.

### HexmakeFile

```typescript
type HexmakeFile = {
  env?: string[]
  rules: Rule[]
}
```

A Hexmake file is a JSON file that has an optional list of allowed environment
variables and a list of rules.

The `env` field lists the names of environment variables that will be passed
through to build commands. Build commands run with a clean environment: only
variables named in `env` are visible to them. Any variable not listed is
stripped out.

This approach helps the build cache work accurately. Commands cannot silently
depend on variables that were not declared. For variables that are declared,
Hexmake knows that a build command may be using them, so it will rerun commands
whenever any of those variables change.

For example, if you allow changing `cc` options via a CFLAGS environment
variable, then you can declare CFLAGS in the `env` field, and Hexmake will
re-run commands whenever that flag changes.

### OutputArtifact

```typescript
type OutputArtifact = string
```

An OutputArtifact is a string that is formatted as
a filesystem path starting with `out/`.
An example is `"out/c/main.o"`.

### Rule

```typescript
type Rule = {
  name: RuleName
  inputs: Artifact[]
  outputs: OutputArtifact[]
  commands: string
}
```

A Rule in a Hexmake file tells the tool how to build an output out of

### RuleName

```typescript
type RuleName = string
```

A rule name is a string that gives a name to a rule.
Typical examples would be `"main.o"` `"test/quick"`.

Rule names are used for output from the tool and on the command
line. On the command line, they give a short way to request
a file to be built, e.g. `hexmake main.o` rather than `hexmake out/c/main.o`.

A rule should follow the rules of a source tree: it is a sequence of filenames,
separated by the slash character, and the first component cannot be `out`.

### SourceTree

```typescript
type SourceTree = string
```

A SourceTree is a string that is formatted as
a filesystem path but that does not begin with `out/`.
It refers to an input file or file tree.

If the build rule for a source tree runs, then it is
required that the source tree refers to an actual file
or directory tree in the original inputs. However, it
is permitted for a source tree to not exist if the
associated build rule never runs.
