"""Safe CAM-CTRL Python sandbox (CFA4-CAMERA-APPS-001 CA2).

A user script may only call an explicit allowlist of engine commands. There is no file
write, no import, and no direct engine or OS access. Syntax errors, forbidden commands,
file-write attempts and infinite loops fail with an error message and never crash.
"""

from __future__ import annotations

import ast
import operator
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

_BINOPS: dict[type[ast.operator], Callable[[Any, Any], Any]] = {
    ast.Add: operator.add,
    ast.Sub: operator.sub,
    ast.Mult: operator.mul,
    ast.Div: operator.truediv,
    ast.FloorDiv: operator.floordiv,
    ast.Mod: operator.mod,
    ast.Pow: operator.pow,
}
_CMPOPS: dict[type[ast.cmpop], Callable[[Any, Any], Any]] = {
    ast.Eq: operator.eq,
    ast.NotEq: operator.ne,
    ast.Lt: operator.lt,
    ast.LtE: operator.le,
    ast.Gt: operator.gt,
    ast.GtE: operator.ge,
    ast.In: lambda a, b: a in b,
    ast.NotIn: lambda a, b: a not in b,
    ast.Is: operator.is_,
    ast.IsNot: operator.is_not,
}
_UNARY: dict[type[ast.unaryop], Callable[[Any], Any]] = {
    ast.UAdd: operator.pos,
    ast.USub: operator.neg,
    ast.Not: operator.not_,
}


class _Break(Exception):
    pass


class _Continue(Exception):
    pass


class _Interpreter:
    """Walk a validated AST. Does not compile or execute Python bytecode."""

    def __init__(self, env: dict[str, Any], budget: int) -> None:
        self.env = env
        self.budget = budget
        self.steps = 0

    def step(self) -> None:
        self.steps += 1
        if self.steps > self.budget:
            raise ScriptError("script exceeded the step budget")

    def run(self, tree: ast.Module) -> None:
        self.exec_body(tree.body)

    def exec_body(self, body: list[ast.stmt]) -> None:
        for stmt in body:
            self.step()
            self.exec_stmt(stmt)

    def exec_stmt(self, node: ast.stmt) -> None:
        if isinstance(node, ast.Pass):
            return
        if isinstance(node, ast.Expr):
            self.eval_expr(node.value)
            return
        if isinstance(node, ast.Assign):
            value = self.eval_expr(node.value)
            for target in node.targets:
                self.assign(target, value)
            return
        if isinstance(node, ast.AugAssign):
            current = self.eval_expr(node.target)
            value = self.eval_expr(node.value)
            op = _BINOPS.get(type(node.op))
            if op is None:
                raise ScriptError("unsupported operator")
            self.assign(node.target, op(current, value))
            return
        if isinstance(node, ast.If):
            branch = node.body if self.eval_expr(node.test) else node.orelse
            self.exec_body(branch)
            return
        if isinstance(node, ast.While):
            while self.eval_expr(node.test):
                self.step()
                try:
                    self.exec_body(node.body)
                except _Continue:
                    continue
                except _Break:
                    break
            else:
                self.exec_body(node.orelse)
            return
        if isinstance(node, ast.For):
            iterable = self.eval_expr(node.iter)
            try:
                iterator = iter(iterable)
            except TypeError as exc:
                raise ScriptError(str(exc)) from exc
            for item in iterator:
                self.step()
                self.assign(node.target, item)
                try:
                    self.exec_body(node.body)
                except _Continue:
                    continue
                except _Break:
                    break
            else:
                self.exec_body(node.orelse)
            return
        if isinstance(node, ast.Break):
            raise _Break()
        if isinstance(node, ast.Continue):
            raise _Continue()
        raise ScriptError(f"unsupported statement `{type(node).__name__}`")

    def assign(self, target: ast.expr, value: Any) -> None:
        if isinstance(target, ast.Name):
            if target.id in _FORBIDDEN_NAMES or target.id.startswith("__"):
                raise ScriptError(f"scripts cannot use `{target.id}`")
            self.env[target.id] = value
            return
        if isinstance(target, ast.Tuple):
            try:
                items = list(value)
            except TypeError as exc:
                raise ScriptError(str(exc)) from exc
            if len(items) != len(target.elts):
                raise ScriptError("assignment size mismatch")
            for elt, item in zip(target.elts, items, strict=True):
                self.assign(elt, item)
            return
        raise ScriptError("unsupported assignment target")

    def eval_expr(self, node: ast.expr) -> Any:
        if isinstance(node, ast.Constant):
            return node.value
        if isinstance(node, ast.Name):
            if node.id in self.env:
                return self.env[node.id]
            raise ScriptError(f"unknown name `{node.id}`")
        if isinstance(node, ast.List):
            return [self.eval_expr(elt) for elt in node.elts]
        if isinstance(node, ast.Tuple):
            return tuple(self.eval_expr(elt) for elt in node.elts)
        if isinstance(node, ast.Dict):
            out: dict[Any, Any] = {}
            for key, value in zip(node.keys, node.values, strict=True):
                if key is None:
                    raise ScriptError("dict unpacking is not allowed")
                out[self.eval_expr(key)] = self.eval_expr(value)
            return out
        if isinstance(node, ast.UnaryOp):
            unary = _UNARY.get(type(node.op))
            if unary is None:
                raise ScriptError("unsupported unary operator")
            return unary(self.eval_expr(node.operand))
        if isinstance(node, ast.BinOp):
            binary = _BINOPS.get(type(node.op))
            if binary is None:
                raise ScriptError("unsupported operator")
            try:
                return binary(self.eval_expr(node.left), self.eval_expr(node.right))
            except Exception as exc:
                raise ScriptError(str(exc)) from exc
        if isinstance(node, ast.BoolOp):
            result: Any = isinstance(node.op, ast.And)
            for part in node.values:
                result = self.eval_expr(part)
                if isinstance(node.op, ast.And) and not result:
                    return result
                if isinstance(node.op, ast.Or) and result:
                    return result
            return result
        if isinstance(node, ast.Compare):
            current: Any = self.eval_expr(node.left)
            for op, comparator in zip(node.ops, node.comparators, strict=True):
                compare = _CMPOPS.get(type(op))
                if compare is None:
                    raise ScriptError("unsupported comparison")
                right = self.eval_expr(comparator)
                if not compare(current, right):
                    return False
                current = right
            return True
        if isinstance(node, ast.IfExp):
            return self.eval_expr(node.body) if self.eval_expr(node.test) else self.eval_expr(node.orelse)
        if isinstance(node, ast.Subscript):
            try:
                return self.eval_expr(node.value)[self.eval_expr(node.slice)]
            except Exception as exc:
                raise ScriptError(str(exc)) from exc
        if isinstance(node, ast.Attribute):
            if node.attr.startswith("_"):
                raise ScriptError("scripts cannot use private attributes")
            obj = self.eval_expr(node.value)
            try:
                return getattr(obj, node.attr)
            except Exception as exc:
                raise ScriptError(str(exc)) from exc
        if isinstance(node, ast.Call):
            return self.eval_call(node)
        raise ScriptError(f"unsupported expression `{type(node).__name__}`")

    def eval_call(self, node: ast.Call) -> Any:
        func = self.eval_expr(node.func)
        if not callable(func):
            raise ScriptError("not callable")
        args = [self.eval_expr(arg) for arg in node.args]
        kwargs: dict[str, Any] = {}
        for kw in node.keywords:
            if kw.arg is None:
                raise ScriptError("keyword unpacking is not allowed")
            kwargs[kw.arg] = self.eval_expr(kw.value)
        try:
            return func(*args, **kwargs)
        except ScriptError:
            raise
        except Exception as exc:
            raise ScriptError(str(exc)) from exc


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
    budget = max(1, int(step_budget))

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

    env: dict[str, Any] = {**_SAFE_BUILTINS, "print": _print, "command": command, "log": log}
    if extra:
        env.update(dict(extra))

    try:
        _Interpreter(env, budget).run(tree)
    except ScriptError:
        raise
    except Exception as exc:
        raise ScriptError(str(exc)) from exc
    return log
