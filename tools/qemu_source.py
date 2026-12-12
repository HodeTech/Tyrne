"""Export the exact clean revision for a disposable guest build."""

import argparse
import os
from pathlib import Path
import subprocess


def head_archive(root: Path) -> bytes:
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=root)

    revision = git("rev-parse", "--verify", "HEAD").strip().decode()
    tree = git("rev-parse", "--verify", revision + "^{tree}").strip().decode()
    # Include the working copy and index in the check. In particular, a
    # staged snapshot must never be presented as the committed revision.
    status = git("status", "--porcelain=v1", "--untracked-files=all",
                 "--ignore-submodules=none")
    if status:
        raise ValueError("private guest tests require a clean HEAD\n" + os.fsdecode(status).rstrip())
    # Status is relative to the current HEAD. Check the index against the
    # captured tree before exporting that fixed commit.
    if git("diff-index", "--cached", "--name-only", "-z", tree, "--"):
        raise ValueError("private guest tests require a clean HEAD: index differs from captured tree")
    print(f"Source tree {tree} revision {revision}", flush=True)
    return git("archive", revision)


def extract_archive(archive: bytes, destination: Path) -> None:
    subprocess.run(["tar", "-xf", "-"], input=archive, cwd=destination, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--export", type=Path, required=True)
    args = parser.parse_args()
    try:
        archive = head_archive(Path(__file__).resolve().parents[1])
        args.export.mkdir()
        extract_archive(archive, args.export)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{error}\n")
