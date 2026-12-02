"""Shared shell helpers for script tests that run bash fragments: pick the right bash and write paths
as bash words. On Windows the bare name `bash` resolves to WSL's System32 bash, which cannot see the
checkout; Git Bash is the one these fragments expect."""

import os
import shlex
import shutil
from pathlib import Path


def bash_path(path):
    """`path` as one bash word; Git Bash understands Windows paths with forward slashes."""
    text = str(path)
    if os.name == "nt":
        text = text.replace("\\", "/")
    return shlex.quote(text)


def git_bash_candidates(git_exe, environ):
    """Candidate bash.exe paths of a Git for Windows install, in priority order, as plain strings so
    the logic is testable on any OS. `git_exe` is the resolved git executable (Windows separators)."""
    candidates = []
    if git_exe:
        parts = str(git_exe).replace("/", "\\").split("\\")
        if len(parts) >= 2 and parts[-2].lower() == "cmd":
            root = "\\".join(parts[:-2])
            candidates.extend((root + "\\bin\\bash.exe", root + "\\usr\\bin\\bash.exe"))
    for variable in ("ProgramFiles", "ProgramFiles(x86)"):
        folder = environ.get(variable)
        if folder:
            candidates.extend((folder + "\\Git\\bin\\bash.exe", folder + "\\Git\\usr\\bin\\bash.exe"))
    return candidates


def script_bash(os_name=None, environ=None, which=shutil.which, is_file=None, realpath=os.path.realpath):
    """The bash these shell fragments expect: on Windows, Git Bash rather than WSL's System32 bash.
    Parameters are injectable so the Windows resolution logic is unit-tested on any OS."""
    os_name = os.name if os_name is None else os_name
    environ = os.environ if environ is None else environ
    is_file = (lambda path: Path(path).is_file()) if is_file is None else is_file
    if os_name != "nt":
        return which("bash")
    git = which("git")
    if git:
        # A git on PATH can be a symlink or shim outside the installation; the bash candidates come
        # from the installation it resolves to, never from the shim's own folder.
        git = realpath(git)
    for candidate in git_bash_candidates(git, environ):
        if is_file(candidate):
            return candidate
    return None
