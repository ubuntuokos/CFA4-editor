"""Safe CAM-CTRL Python sandbox (CFA4-CAMERA-APPS-001 CA2).

A user script may only call an explicit allowlist of engine commands. There is no file
write, no import, and no direct engine or OS access. Syntax errors, forbidden commands,
file-write attempts and infinite loops fail with an error message and never crash.
"""

from __future__ import annotations

import ast
from collections.abc import Callable, Mapping
from typing import Any

# Same allowlist as crates/camera-apps CTRL_ALLOWED_COMMANDS, plus the CAM-CTRL queries a
# script needs while it runs. File, prefs and human_only commands stay off the list.
SCRIPT_ALLOWLIST: frozenset[str] = frozenset(
    {
        "playback.toggle",
        "playback.stop",
        "playback.forward",
        "playback.reverse",
        "playhead.set",
        "playhead.step",
        "playhead.stepForward",
        "playhead.stepBack",
        "playhead.start",
        "playhead.end",
        "markers.add",
        "camera.ctrl.track.list",
        "camera.ctrl.track.start",
        "camera.ctrl.track.stop",
        "camera.ctrl.track.clear",
        "camera.ctrl.binding.list",
        "camera.ctrl.binding.set",
        "camera.ctrl.script.stop",
    }
)

DEFAULT_STEP_BUDGET = 100_000
MAX_SOURCE_CHARS = 1_000_000

_FORBIDDEN_NAMES = frozenset(
    {
        "open",
        "exec",
        "eval",
        "compile",
        "__import__",
        "input",
        "breakpoint",
        "globals",
        "locals",
        "vars",
        "getattr",
        "setattr",
        "delattr",
        "hasattr",
        "memoryview",
        "exit",
        "quit",
        "help",
        "copyright",
        "credits",
        "license",
    }
)

_SAFE_BUILTINS: dict[str, Any] = {
    "abs": abs,
    "min": min,
    "max": max,
    "len": len,
    "range": range,
    "int": int,
    "float": float,
    "str": str,
    "bool": bool,
    "list": list,
    "dict": dict,
    "tuple": tuple,
    "enumerate": enumerate,
    "zip": zip,
    "sorted": sorted,
    "reversed": reversed,
    "sum": sum,
    "round": round,
    "True": True,
    "False": False,
    "None": None,
}


class ScriptError(Exception):
    """A script that must stop with a message, never a crash."""


class _Guard(ast.NodeVisitor):
    def visit_Import(self, node: ast.Import) -> None:
        raise ScriptError("scripts cannot import modules")

    def visit_ImportFrom(self, node: ast.ImportFrom) -> None:
        raise ScriptError("scripts cannot import modules")

    def visit_With(self, node: ast.With) -> None:
        raise ScriptError("scripts cannot open files")

    def visit_AsyncWith(self, node: ast.AsyncWith) -> None:
        raise ScriptError("scripts cannot open files")

    def visit_Attribute(self, node: ast.Attribute) -> None:
        if node.attr.startswith("_"):
            raise ScriptError("scripts cannot use private attributes")
        self.generic_visit(node)

    def visit_Name(self, node: ast.Name) -> None:
        if node.id in _FORBIDDEN_NAMES or node.id.startswith("__"):
            raise ScriptError(f"scripts cannot use `{node.id}`")
        self.generic_visit(node)

    def visit_Call(self, node: ast.Call) -> None:
        func = node.func
        if isinstance(func, ast.Name) and (func.id in _FORBIDDEN_NAMES or func.id.startswith("__")):
            raise ScriptError(f"scripts cannot call `{func.id}`")
        self.generic_visit(node)


def validate_source(source: str) -> ast.Module:
    if not isinstance(source, str):
        raise ScriptError("script source must be text")
    if len(source) > MAX_SOURCE_CHARS:
        raise ScriptError("script is too large")
    try:
        parsed = ast.parse(source, mode="exec")
    except SyntaxError as exc:
        raise ScriptError(f"syntax error: {exc.msg}") from exc
    if not isinstance(parsed, ast.Module):
        raise ScriptError("script source must be a module")
    _Guard().visit(parsed)
    return parsed


ExecuteFn = Callable[[str, dict[str, Any]], Any]


def run_script(
    source: str,
    execute: ExecuteFn,
    *,
    step_budget: int = DEFAULT_STEP_BUDGET,
    extra: Mapping[str, Any] | None = None,
) -> list[str]:
    """Run ``source`` in the sandbox. Returns log lines. Raises ``ScriptError`` on failure."""
    tree = validate_source(source)
    log: list[str] = []
    steps = {"n": 0}
    budget = max(1, int(step_budget))

    def tracer(frame: Any, event: str, arg: Any) -> Any:
        if event == "line":
            steps["n"] += 1
            if steps["n"] > budget:
                raise ScriptError("script exceeded the step budget")
        return tracer

    def command(cmd: str, params: dict[str, Any] | None = None) -> Any:
        if not isinstance(cmd, str) or cmd not in SCRIPT_ALLOWLIST:
            raise ScriptError(f"command `{cmd}` is not allowed")
        payload = params if isinstance(params, dict) else {}
        try:
            return execute(cmd, payload)
        except ScriptError:
            raise
        except Exception as exc:  # engine errors become script errors
            raise ScriptError(str(exc)) from exc

    def _print(*args: Any, **_kwargs: Any) -> None:
        log.append(" ".join(str(a) for a in args))

    env: dict[str, Any] = {
        "__builtins__": {**_SAFE_BUILTINS, "print": _print},
        "command": command,
        "log": log,
    }
    if extra:
        env.update(dict(extra))

    import sys

    old = sys.gettrace()
    sys.settrace(tracer)
    try:
        compiled = compile(tree, "<camera-ctrl-script>", "exec")
        exec(compiled, env, env)  # noqa: S102 — sandbox: AST-validated, allowlisted builtins
    except ScriptError:
        raise
    except Exception as exc:
        raise ScriptError(str(exc)) from exc
    finally:
        sys.settrace(old)
    return log
