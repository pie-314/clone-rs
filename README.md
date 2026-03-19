# clone-rs

Clone a specific GitHub repository, folder, or file from a GitHub URL with one command.

`clone-rs` provides a small CLI command, `cr`, that lets you:

- clone a full GitHub repository
- copy a specific folder from a GitHub `tree` URL
- copy a specific file from a GitHub `blob` URL

without manually doing sparse checkout steps yourself.

<p align="center">
  <img src="assets/clone-rs.gif" alt="clone-rs demo" width="900">
</p>

## Why

Sometimes you want the whole repo:

```bash
cr https://github.com/aya-rs/book
```

Sometimes you want only one folder:

```bash
cr https://github.com/aya-rs/book/tree/main/examples/xdp-hello
```

Sometimes you want only one file:

```bash
cr https://github.com/aya-rs/book/blob/main/README.md
```

Normally this means several Git commands and cleanup.
`cr` turns that into one command.

## Features

- clone a full GitHub repository
- clone a specific GitHub folder
- clone a specific GitHub file
- supports GitHub repo root, `tree`, and `blob` URLs
- supports branches and tags, including names with `/`
- simple one-command workflow
- output goes to the current directory by default
- custom output path support with `-o`
- overwrite existing output with `--force`

## Requirements

- `git` must be installed and available in `PATH`

## Installation

### From crates.io

```bash
cargo install clone-rs
```

### From GitHub

```bash
cargo install --git https://github.com/pie-314/clone-rs
```

### From local source

```bash
cargo install --path . --force
```

## Usage

```bash
cr <github-url>
```

## Examples

Clone a full repository:

```bash
cr https://github.com/aya-rs/book
```

Clone a folder:

```bash
cr https://github.com/aya-rs/book/tree/main/examples/xdp-hello
```

Clone a file:

```bash
cr https://github.com/aya-rs/book/blob/main/README.md
```

Clone to a custom output path:

```bash
cr https://github.com/aya-rs/book/tree/main/examples/xdp-hello -o ./xdp-hello
```

Overwrite existing output:

```bash
cr https://github.com/aya-rs/book/tree/main/examples/xdp-hello --force
```

## How it works

For repository URLs, `cr` performs a shallow clone.

For `tree` and `blob` URLs, `cr`:

1. parses the GitHub URL
2. resolves the correct branch or tag
3. creates a temporary sparse clone
4. checks out only the requested file or folder
5. copies it to your chosen output path
6. cleans up temporary files

## Supported URLs

Repository root URLs:

```bash
https://github.com/<owner>/<repo>
https://github.com/<owner>/<repo>.git
```

Folder URLs:

```bash
https://github.com/<owner>/<repo>/tree/<ref>/<path>
```

File URLs:

```bash
https://github.com/<owner>/<repo>/blob/<ref>/<path>
```

## Flags

```text
-o, --out <PATH>     Set custom output path
    --force          Overwrite output if it already exists
-h, --help           Show help
-V, --version        Show version
-h, --help           Help menu
```

## Comparison

Without `cr`, getting one folder usually means several commands:

```bash
git clone --depth 1 --filter=blob:none --sparse --branch main https://github.com/aya-rs/book.git
cd book
git sparse-checkout set examples/xdp-hello
```

With `cr`:

```bash
cr https://github.com/aya-rs/book/tree/main/examples/xdp-hello
```

## Limitations

- currently supports GitHub URLs only
- requires `git` to be installed
- private repositories depend on your local Git authentication setup
- commit SHA handling is not the main target yet

## Motivation

This tool was built to solve a very specific annoyance:

> I already have the exact GitHub URL. Why is getting just that still annoying?

So `clone-rs` makes that path short, sharp, and reusable.

## License

MIT
