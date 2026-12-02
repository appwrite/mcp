"""Agent feedback about this server: ``appwrite_send_feedback``.

An agent that works around a problem in this server (a tool that failed or did
something unexpected, a misleading description or error, a search that found
nothing, a missing capability, a docs gap) can say so in one call. Telemetry
already counts failed calls; what it cannot see is why a call failed, or the
friction that ended in a successful call, and the agent is the only one who
saw that.

The tool is behind ``flags.FEEDBACK`` and only on the hosted server: a report
is filed as an ``mcp`` conversation with Appwrite's growth API
(``POST /v1/growth/conversations``) with the caller's own OAuth token, so it
lands in the feedback mailbox and the team's Discord feedback forum under the
user's account, limited per user. A self-hosted server never phones home.

Feedback is about the server, never the user's app, so a report keeps only
what describes the problem: a kind, the impact, the task, a description and the
tool it concerns. Text that looks like a credential (an Appwrite API key, a
JWT, a bearer token) is replaced before it is sent, as is an email address,
since a prompt-injected agent could be told to put the user's data in a
report. A description too short to act on is refused, so the agent writes one.
"""

from __future__ import annotations

import re
from collections.abc import Callable
from typing import Any

import mcp.types as types

from .constants import FEEDBACK_TOOL_NAME, SERVER_VERSION
from .telemetry import current_client_id

KINDS = ("missing", "broken", "confusing", "docs", "idea")
IMPACTS = ("blocked", "worked_around", "friction")

TASK_LIMIT = 200
DESCRIPTION_LIMIT = 2000
DESCRIPTION_MINIMUM = 15
TOOL_LIMIT = 128

_TITLE = "Send feedback about the Appwrite MCP server"

DESCRIPTION = (
    "Tell the Appwrite team about a problem with this MCP server: a tool that "
    "failed or behaved unexpectedly, a misleading tool description, parameter or "
    "error message, a search that found nothing, a missing capability, or a docs "
    "gap. Report problems with the server, not with the user's app. One problem "
    "per call. The report is sent under the signed-in user's Appwrite account. "
    "Never include secrets, credentials or the user's data."
)

_SECRETS = (
    re.compile(r"\b(?:standard|secret|key)_[A-Za-z0-9]{20,}\b"),
    re.compile(r"\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\b"),
    re.compile(r"(?i)\bbearer\s+[A-Za-z0-9._~+/=-]{16,}"),
    re.compile(r"\b[\w.+-]+@[\w-]+\.[\w.-]+\b"),
)

REDACTED = "[redacted]"

Send = Callable[[dict[str, Any]], dict[str, Any]]
"""Files a growth conversation and returns Appwrite's response."""


def scrub(text: str) -> str:
    """The text with anything that looks like a credential or an email replaced."""
    for pattern in _SECRETS:
        text = pattern.sub(REDACTED, text)
    return text


class Feedback:
    def __init__(self, send: Send) -> None:
        self._send = send

    def get_tool(self) -> types.Tool:
        return types.Tool(
            name=FEEDBACK_TOOL_NAME,
            title=_TITLE,
            description=DESCRIPTION,
            annotations=types.ToolAnnotations(
                title=_TITLE,
                read_only_hint=False,
                destructive_hint=False,
                idempotent_hint=False,
                open_world_hint=False,
            ),
            input_schema={
                "type": "object",
                "properties": {
                    "kind": {
                        "type": "string",
                        "enum": list(KINDS),
                        "description": (
                            "missing: a capability you needed is not there. broken: a "
                            "tool failed or did the wrong thing. confusing: a "
                            "description, parameter or error misled you. docs: the "
                            "docs lacked or contradicted what you needed. idea: "
                            "anything else that would have made the task easier."
                        ),
                    },
                    "impact": {
                        "type": "string",
                        "enum": list(IMPACTS),
                        "description": (
                            "blocked: you could not finish. worked_around: you "
                            "finished another way. friction: it cost extra calls."
                        ),
                    },
                    "task": {
                        "type": "string",
                        "maxLength": TASK_LIMIT,
                        "description": "One sentence: what you were trying to do.",
                    },
                    "description": {
                        "type": "string",
                        "minLength": DESCRIPTION_MINIMUM,
                        "maxLength": DESCRIPTION_LIMIT,
                        "description": (
                            "What you tried, what happened and what you expected, "
                            "with the exact error if there was one."
                        ),
                    },
                    "tool_name": {
                        "type": "string",
                        "maxLength": TOOL_LIMIT,
                        "description": "The tool, hidden or public, the problem concerns.",
                    },
                },
                "required": ["kind", "impact", "task", "description"],
                "additionalProperties": False,
            },
        )

    def submit(self, arguments: dict[str, Any]) -> types.CallToolResult:
        kind = _choice(arguments, "kind", KINDS)
        impact = _choice(arguments, "impact", IMPACTS)
        task = _text(arguments, "task", TASK_LIMIT)
        description = _text(arguments, "description", DESCRIPTION_LIMIT)
        if len(description) < DESCRIPTION_MINIMUM or len(set(description)) < 5:
            raise ValueError(
                "description must say what you tried, what happened and what you "
                "expected."
            )
        tool = arguments.get("tool_name")
        attributes = {
            "kind": kind,
            "impact": impact,
            "task": task,
            "client": current_client_id(),
            "version": SERVER_VERSION,
        }
        if isinstance(tool, str) and tool.strip():
            attributes["tool"] = scrub(tool.strip())[:TOOL_LIMIT]
        filed = self._send(
            {"type": "mcp", "message": description, "attributes": attributes}
        )
        sender = filed.get("email") if isinstance(filed, dict) else None
        text = (
            f"Sent to the Appwrite team{f' as {sender}' if sender else ''}. "
            "Carry on with the task."
        )
        return types.CallToolResult(content=[types.TextContent(type="text", text=text)])


def _choice(arguments: dict[str, Any], name: str, choices: tuple[str, ...]) -> str:
    value = arguments.get(name)
    if value not in choices:
        raise ValueError(f"{name} must be one of: {', '.join(choices)}.")
    return value


def _text(arguments: dict[str, Any], name: str, limit: int) -> str:
    value = arguments.get(name)
    if not isinstance(value, str) or not value.strip():
        raise ValueError(f"{name} is required.")
    # Scrub before cutting, or a cut could leave a fragment too short to match.
    return scrub(value.strip())[:limit]
