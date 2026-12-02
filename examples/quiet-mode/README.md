# Example: quiet mode

This example shows how to use `hexmake -q` in a wrapper script, so that a
program is rebuilt as needed but the build produces no output unless
something goes wrong.

## Files

- `src/add.c`: a small C program that adds up its arguments and prints the sum.
- `Hexmake`: one rule, `add`, that compiles `src/add.c` to `out/add`.
- `add`: a shell script that builds `out/add` with `hexmake -q`, then runs it,
  passing its arguments through.

## Running it

```
$ ./add 1 2 3
6
```

The first run compiles the program, and later runs retrieve it from
Hexmake's cache. Either way, the only output is the program's own.

If the build fails, for example because of a compile error, Hexmake prints
the error and exits non-zero. The script stops there and does not run the
program:

```
$ ./add 1 2
[add] src/add.c:18:1: error: expected '=', ',', ';', 'asm' or '__attribute__' at end of input
[add] Command failed!
  Command: cc -o out/add src/add.c
  Work directory: .hex/work/0
Error: BUILD FAILED
```

## How the script works

```sh
script_dir=$(dirname "$0")
(cd "$script_dir" && "${HEXMAKE:-hexmake}" -q add)

exec "$script_dir/out/add" "$@"
```

- Hexmake reads the `Hexmake` file in the current directory, so the script
  changes to its own directory first. It does that in a subshell, so the
  program itself runs in the caller's directory.
- `-q` suppresses Hexmake's progress messages, such as `[add] Running: ...`
  and `[add] Retrieved outputs from cache`, and the output of build commands
  that succeed.
- `set -e` at the top of the script makes it stop if the build fails.
- The script runs `hexmake` from your `PATH`. To use a different binary, set
  `HEXMAKE`, for example `HEXMAKE=../../target/debug/hexmake ./add 1 2`.
