#!/usr/bin/env python3
"""Flowkit CLI: the standalone AI coding workflow kit.

Flowkit turns one idea into shipped, reviewed work:

    grill with docs -> spec -> tickets -> implement each ticket in a fresh
    session in its own git worktree -> two-axis review -> retro, plus a daily
    architecture pass (deep modules, one approved refactor per PR)

It needs only Python 3 (standard library) and git for worktrees. Everything it
writes lives in the project folder:

    GLOSSARY.md                  domain language
    docs/adr/NNNN-slug.md        architectural decision records
    docs/specs/<slug>.md         specifications
    docs/tickets/<feature>/NN-slug.md   agent-sized tickets + blocked-by edges
    docs/reviews/                two-axis review and architecture reports
    docs/retros/                 short retro notes
    docs/CODING_STANDARDS.md     review standards
    .agents/skills/flow-*/       installed skills (flow.py install)
    AGENTS.md                    navigation block (flowkit:start/end)

Every command accepts `--project DIR` (default: current folder) and `--json`
(one JSON object on stdout). Options normally go after the command, for
example: flow.py prompt grill --idea "improve the teleprompter" --json
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import subprocess
import sys
from pathlib import Path

KIT_DIR = Path(__file__).resolve().parent
SKILLS_DIR = KIT_DIR / "skills"
TEMPLATES_DIR = KIT_DIR / "templates"

FLOW_START = "<!-- flowkit:start -->"
FLOW_END = "<!-- flowkit:end -->"
STATUSES = ["ready-for-agent", "in-progress", "review", "done", "blocked"]
PROMPT_STEPS = ["grill", "glossary", "adr", "spec", "tickets", "review", "retro", "arch"]
NOT_INITIALIZED = "Flowkit is not initialized in this project. Run flow.py init first."

GLOSSARY_TERM_RE = re.compile(r"^- \*\*(.+?)\*\*:\s*(.*)$")
STATUS_RE = re.compile(
    r"^\s*(?:[-*+]\s*)?(?:\*\*Status:\*\*|\*\*Status\*\*:|Status:)\s*(.+?)\s*$",
    re.IGNORECASE,
)
BLOCKED_RE = re.compile(
    r"^\s*(?:[-*+]\s*)?(?:\*\*Blocked by:\*\*|\*\*Blocked by\*\*:|Blocked by:)\s*(.*)$",
    re.IGNORECASE,
)
SLUG_RE = re.compile(r"^[a-z0-9][a-z0-9-]*$")


class FlowError(Exception):
    """A user-facing Flowkit error."""


# --------------------------------------------------------------------- helpers


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""


def skill_text(name: str) -> str:
    return read_text(SKILLS_DIR / name / "SKILL.md").strip()


def template_text(name: str) -> str:
    return read_text(TEMPLATES_DIR / name).strip()


def kit_cmd(args_line: str) -> str:
    """Absolute, copy-pasteable kit command for generated prompts."""
    py = sys.executable or "python3"
    return f'"{py}" "{Path(__file__).resolve()}" {args_line}'


def proj_rel(project: Path, path: Path) -> str:
    try:
        return path.resolve().relative_to(project.resolve()).as_posix()
    except (ValueError, OSError):
        return path.as_posix()


def project_root(args) -> Path:
    raw = getattr(args, "project", None) or os.getcwd()
    p = Path(raw).expanduser()
    try:
        p = p.resolve()
    except OSError:
        pass
    if not p.is_dir():
        raise FlowError(f"Project folder not found: {raw}")
    return p


def today() -> str:
    return datetime.date.today().isoformat()


def slugify(text: str, limit: int = 48) -> str:
    s = re.sub(r"[^a-z0-9]+", "-", str(text).lower()).strip("-")
    if len(s) > limit:
        s = s[:limit].rstrip("-")
    return s or "item"


def valid_slug(slug: str) -> bool:
    return bool(slug) and len(slug) <= 48 and bool(SLUG_RE.match(slug))


def title_from_slug(slug: str) -> str:
    words = [w.capitalize() for w in slug.replace("_", "-").split("-") if w]
    return " ".join(words) or slug


def require_init(project: Path) -> None:
    if not (project / "GLOSSARY.md").is_file():
        raise FlowError(NOT_INITIALIZED)


# ----------------------------------------------------------------------- git


def run_git(args, cwd: Path):
    try:
        return subprocess.run(
            ["git", "-C", str(cwd)] + list(args),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except FileNotFoundError:
        raise FlowError(
            "git is required for Flowkit worktrees but was not found on PATH."
        )
    except OSError as exc:
        raise FlowError(f"could not run git: {exc}")


def git_text(cwd: Path, args) -> str:
    r = run_git(args, cwd)
    if r.returncode != 0:
        return ""
    return (r.stdout or "").strip()


def git_ok(cwd: Path, args) -> bool:
    try:
        return run_git(args, cwd).returncode == 0
    except FlowError:
        return False


def repo_top(project: Path):
    out = git_text(project, ["rev-parse", "--show-toplevel"])
    if not out:
        return None
    try:
        return Path(out).resolve()
    except OSError:
        return Path(out)


def worktrees_base(explicit=None) -> Path:
    cand = (explicit or "").strip() or os.environ.get("FLOWKIT_WORKTREES", "").strip()
    if not cand:
        home = os.environ.get("FLOWKIT_HOME", "").strip() or os.path.join(
            os.path.expanduser("~"), ".flowkit"
        )
        cand = os.path.join(home, "worktrees")
    return Path(cand).expanduser().resolve()


def sanitize_repo_name(name: str) -> str:
    s = re.sub(r"[^a-z0-9_-]+", "-", name.lower()).strip("-")
    return s or "project"


def expected_worktree(top: Path, ticket: dict, explicit_wt=None) -> Path:
    base = worktrees_base(explicit_wt)
    repo = sanitize_repo_name(top.name)
    return base / f"{repo}-{ticket['feature']}-{ticket['number_padded']}-{ticket['slug']}"


def ticket_branch(ticket: dict) -> str:
    return f"flow/{ticket['feature']}-{ticket['number_padded']}"


def review_base(cwd: Path, explicit=None) -> str:
    if explicit and explicit.strip():
        return explicit.strip()
    for branch in ("main", "master"):
        if git_ok(cwd, ["rev-parse", "--verify", "--quiet", branch]):
            mb = git_text(cwd, ["merge-base", "HEAD", branch])
            if mb:
                return mb
    prev = git_text(cwd, ["rev-parse", "--verify", "--quiet", "HEAD~1"])
    if prev:
        return prev
    return ""


def diff_stat(cwd: Path, base: str) -> str:
    if not base:
        return ""
    r = run_git(["diff", "--stat", f"{base}...HEAD"], cwd)
    if r.returncode != 0:
        r = run_git(["diff", "--stat", base, "HEAD"], cwd)
    if r.returncode != 0:
        return ""
    return (r.stdout or "").strip()


def resolve_commit_base(cwd: Path, explicit: str = "") -> str:
    """Commit SHA the ticket branch is compared against."""
    explicit = (explicit or "").strip()
    if explicit:
        mb = git_text(cwd, ["merge-base", "HEAD", explicit])
        if mb:
            return mb
        return (
            git_text(cwd, ["rev-parse", "--verify", "--quiet", f"{explicit}^{{commit}}"])
            or explicit
        )
    return review_base(cwd)


# ---------------------------------------------------------------------- docs


def parse_glossary(text: str):
    terms = []
    in_comment = False
    for raw in text.splitlines():
        line = raw.strip()
        if in_comment:
            if "-->" in line:
                in_comment = False
            continue
        if line.startswith("<!--"):
            if "-->" not in line or not line.rstrip().endswith("-->"):
                in_comment = True
            continue
        if not line.startswith("- **"):
            continue
        m = GLOSSARY_TERM_RE.match(line)
        if not m:
            continue
        term = m.group(1).strip()
        rest = m.group(2).strip()
        avoid = ""
        parts = re.split(r"\s+_Avoid_:\s*", rest, maxsplit=1)
        if len(parts) == 2:
            rest, avoid = parts[0].strip(), parts[1].strip()
        terms.append({"term": term, "definition": rest, "avoid": avoid})
    return terms


def list_adrs(project: Path):
    root = project / "docs" / "adr"
    out = []
    if not root.is_dir():
        return out
    for f in sorted(root.glob("*.md"), key=lambda p: p.name):
        m = re.match(r"^(\d+)[-_](.*)\.md$", f.name)
        if not m:
            continue
        title = ""
        for line in read_text(f).splitlines():
            if line.startswith("# "):
                title = line[2:].strip()
                break
        out.append(
            {
                "file": proj_rel(project, f),
                "number": int(m.group(1)),
                "title": title or m.group(2),
            }
        )
    return out


def list_specs(project: Path):
    root = project / "docs" / "specs"
    out = []
    if not root.is_dir():
        return out
    for f in sorted(root.glob("*.md"), key=lambda p: p.name):
        title = ""
        for line in read_text(f).splitlines():
            if line.startswith("# "):
                title = line[2:].strip()
                break
        out.append(
            {
                "file": proj_rel(project, f),
                "feature": f.stem,
                "title": title or f.stem,
            }
        )
    return out


def norm_ticket_part(part: str) -> str:
    part = part.strip().lstrip("#")
    m = re.match(r"^(\d+)(?:[-_].*)?$", part)
    if m:
        return f"{int(m.group(1)):02d}"
    return part


def parse_blocked(raw: str):
    raw = (raw or "").strip()
    if not raw:
        return []
    low = raw.lower()
    if low.startswith("none") or low in {"-", "—", "n/a"}:
        return []
    raw = re.sub(r"\(.*?\)", " ", raw)
    out = []
    for token in re.split(r"[,\s]+", raw):
        token = token.strip().lstrip("#").strip()
        if not token:
            continue
        if token.lower() in {"none", "and", "can", "start", "immediately", "-", "—"}:
            continue
        out.append(token)
    return out


def blocker_id(token: str, feature: str) -> str:
    token = token.strip().lstrip("#")
    if "/" in token:
        feat, rest = token.split("/", 1)
        return f"{feat}/{norm_ticket_part(rest)}"
    return f"{feature}/{norm_ticket_part(token)}"


def parse_ticket_file(project: Path, feature: str, number: int, slug: str, path: Path):
    text = read_text(path)
    title = ""
    status = ""
    blocked_raw = ""
    for line in text.splitlines():
        if not title and line.startswith("# "):
            heading = line[2:].strip()
            title = re.sub(r"^\d+\s*[:.)\-]\s*", "", heading).strip() or heading
            continue
        if not status:
            m = STATUS_RE.match(line)
            if m:
                status = m.group(1).strip().strip("`*_ .").lower()
        if not blocked_raw:
            m = BLOCKED_RE.match(line)
            if m:
                blocked_raw = m.group(1).strip()
    number_padded = f"{number:02d}"
    return {
        "id": f"{feature}/{number_padded}",
        "feature": feature,
        "number": number,
        "number_padded": number_padded,
        "slug": slug,
        "title": title or title_from_slug(slug),
        "status": status or "ready-for-agent",
        "blocked_by": parse_blocked(blocked_raw),
        "blocked_raw": blocked_raw,
        "file": proj_rel(project, path),
    }


def load_tickets(project: Path):
    root = project / "docs" / "tickets"
    tickets = []
    if not root.is_dir():
        return tickets
    for fdir in sorted([d for d in root.iterdir() if d.is_dir()], key=lambda d: d.name):
        feature = fdir.name
        for f in sorted(fdir.glob("*.md"), key=lambda p: p.name):
            m = re.match(r"^(\d+)[-_](.+)\.md$", f.name)
            if not m:
                continue
            tickets.append(
                parse_ticket_file(project, feature, int(m.group(1)), m.group(2), f)
            )
    by_id = {t["id"]: t for t in tickets}
    for t in tickets:
        t["blocked_by_ids"] = [blocker_id(tok, t["feature"]) for tok in t["blocked_by"]]
        t["ready"] = t["status"] == "ready-for-agent" and all(
            bid in by_id and by_id[bid]["status"] == "done"
            for bid in t["blocked_by_ids"]
        )
    return tickets


def frontier_ids(tickets):
    return [t["id"] for t in tickets if t["ready"]]


def set_ticket_status(project: Path, ticket: dict, status: str) -> None:
    if status not in STATUSES:
        raise FlowError(
            f"Unknown status '{status}'. Use one of: {', '.join(STATUSES)}."
        )
    path = project / ticket["file"]
    lines = read_text(path).splitlines()
    newline = f"**Status:** {status}"
    replaced = False
    for i, line in enumerate(lines):
        if STATUS_RE.match(line):
            lines[i] = newline
            replaced = True
            break
    if not replaced:
        insert_at = 0
        for i, line in enumerate(lines):
            if line.startswith("# "):
                insert_at = i + 1
                break
        lines.insert(insert_at, "")
        lines.insert(insert_at + 1, newline)
    path.write_text("\n".join(lines).rstrip("\n") + "\n", encoding="utf-8")
    ticket["status"] = status


def newest_feature(project: Path):
    cands = []
    sdir = project / "docs" / "specs"
    if sdir.is_dir():
        for f in sdir.glob("*.md"):
            try:
                cands.append((f.stat().st_mtime, f.stem, f.stem))
            except OSError:
                pass
    tdir = project / "docs" / "tickets"
    if tdir.is_dir():
        for d in tdir.iterdir():
            if not d.is_dir():
                continue
            files = list(d.glob("*.md"))
            if files:
                try:
                    mt = max(f.stat().st_mtime for f in files)
                except OSError:
                    mt = 0.0
                cands.append((mt, d.name, d.name))
    if not cands:
        return None
    cands.sort(key=lambda x: (x[0], x[1]))
    return cands[-1][2]


def resolve_ticket_ref(project: Path, ref: str, tickets=None) -> dict:
    tickets = load_tickets(project) if tickets is None else tickets
    ref = (ref or "").strip()
    if not ref:
        raise FlowError("No ticket given. Pass <feature>/<NN>.")
    if "/" in ref:
        feat, rest = ref.split("/", 1)
        want = norm_ticket_part(rest)
        for t in tickets:
            if t["feature"].lower() != feat.lower():
                continue
            if (
                t["number_padded"] == want
                or t["slug"].lower() == rest.lower()
                or f"{t['number_padded']}-{t['slug']}".lower() == rest.lower()
            ):
                return t
        raise FlowError(f"Ticket not found: {ref}")
    m = re.match(r"^(\d+)(?:[-_].*)?$", ref)
    matches = []
    for t in tickets:
        if m and t["number"] == int(m.group(1)):
            matches.append(t)
        elif t["slug"].lower() == ref.lower() or t["id"].lower() == ref.lower():
            matches.append(t)
    if len(matches) == 1:
        return matches[0]
    if len(matches) > 1:
        raise FlowError(f"Ticket {ref} is ambiguous; use <feature>/{ref}.")
    raise FlowError(f"Ticket not found: {ref}")


def pick_implement_ticket(project: Path, ref: str):
    tickets = load_tickets(project)
    ref = (ref or "").strip()
    if not ref:
        ready = [t for t in tickets if t["ready"]]
        if not ready:
            raise FlowError("No ready ticket. Run tickets or unblock one first.")
        return ready[0], tickets
    if "/" not in ref and valid_slug(ref) and any(t["feature"] == ref for t in tickets):
        ready = [t for t in tickets if t["feature"] == ref and t["ready"]]
        if not ready:
            raise FlowError(f"No ready ticket in {ref}. Run tickets or unblock one first.")
        return ready[0], tickets
    return resolve_ticket_ref(project, ref, tickets), tickets


# --------------------------------------------------------------------- prompts


def docs_context_lines(project: Path):
    adrs = list_adrs(project)
    specs = list_specs(project)
    lines = ["- Glossary: `GLOSSARY.md`"]
    if adrs:
        listed = "; ".join(f"`{a['file']}` ({a['title']})" for a in adrs[:20])
        if len(adrs) > 20:
            listed += f"; … {len(adrs) - 20} more"
        lines.append(f"- ADRs: `docs/adr/` ({len(adrs)} found: {listed})")
    else:
        lines.append("- ADRs: `docs/adr/` (0 found)")
    if specs:
        listed = "; ".join(f"`{s['file']}` ({s['title']})" for s in specs[:20])
        lines.append(f"- Specs: `docs/specs/` ({len(specs)} found: {listed})")
    else:
        lines.append("- Specs: `docs/specs/` (0 found)")
    lines += [
        "- Tickets: `docs/tickets/`",
        "- Reviews: `docs/reviews/`",
        "- Retros: `docs/retros/`",
        "- Coding standards: `docs/CODING_STANDARDS.md`",
    ]
    return lines


def assemble_prompt(
    title: str,
    project: Path,
    meta_lines,
    skill_name: str,
    template_name: str,
    context_blocks,
    session_text: str,
) -> str:
    parts = [f"# Flowkit: {title}", "", f"Project: {project}"]
    parts += [line for line in meta_lines if line]
    parts += [
        "",
        f"## Skill: {skill_name}",
        "",
        skill_text(skill_name),
        "",
        f"## Template: {template_name}",
        "",
        template_text(template_name),
        "",
        "## Project context",
        "",
    ]
    parts += docs_context_lines(project)
    parts += [
        "",
        "Follow the skill above from this prompt alone; it works even when the "
        "project has no installed skills. Default reasoning effort is medium "
        "(also for code exploration); use high only for deep work (research, "
        "debugging, performance, verification); keep max/ultra reserved.",
    ]
    for heading, body in context_blocks:
        body = (body or "").strip()
        if not body:
            continue
        parts += ["", f"### {heading}", "", body]
    parts += ["", "## This session", "", session_text.strip(), ""]
    return "\n".join(parts)


def adr_filename_hint(project: Path, idea: str):
    adrs = list_adrs(project)
    next_num = (max((a["number"] for a in adrs), default=0)) + 1
    slug = slugify(idea, 40) if idea else "decision"
    return f"docs/adr/{next_num:04d}-{slug}.md", next_num


def build_grill_prompt(project: Path, idea: str) -> str:
    meta = [f"Idea: {idea}" if idea else "Idea: (ask the user for the idea first)"]
    blocks = [("Current GLOSSARY.md", read_text(project / "GLOSSARY.md"))]
    session = (
        "Start a Grill with docs session for this project. Run grilling as the "
        "skill describes: explore the codebase, read GLOSSARY.md, docs/adr/, and "
        "docs/CODING_STANDARDS.md, then ask only the frontier questions in rounds "
        "using the ❓ Q<n> / ➡️ format and wait for the user's answers before the "
        "next round. Update GLOSSARY.md when terms settle, and offer an ADR only "
        "when all three ADR tests pass. When the design is settled, state the "
        "chosen path: for a small change that fits this session (under roughly "
        "150k tokens) implement it directly; for larger work write a spec "
        "(the Flowkit `prompt spec` step) and then split it into tickets. Do not write "
        "project code before the user answers the frontier."
    )
    return assemble_prompt(
        "Grill with docs",
        project,
        meta,
        "grill-with-docs",
        "GLOSSARY.md",
        blocks,
        session,
    )


def build_glossary_prompt(project: Path, focus: str) -> str:
    meta = [f"Focus: {focus}" if focus else ""]
    blocks = [("Current GLOSSARY.md", read_text(project / "GLOSSARY.md"))]
    focus_line = f" Start with: {focus}." if focus else ""
    session = (
        "Apply domain modeling to this project's glossary. Sharpen or add terms, "
        "challenge vague or conflicting words, test relationships with concrete "
        "edge cases, keep only domain language (not implementation notes, specs, "
        "or scratchpad decisions), and update GLOSSARY.md in place using the "
        "format above." + focus_line + " If a decision also passes all three ADR "
        "tests, offer it as an ADR instead of writing one silently."
    )
    return assemble_prompt(
        "Domain modeling: glossary",
        project,
        meta,
        "domain-modeling",
        "GLOSSARY.md",
        blocks,
        session,
    )


def build_adr_prompt(project: Path, idea: str) -> tuple:
    adrs = list_adrs(project)
    suggested, next_num = adr_filename_hint(project, idea)
    meta = [
        f"Decision: {idea}" if idea else "Decision: (use the decision from this conversation)",
        f"Next ADR path: {suggested}",
    ]
    listed = "\n".join(f"- `{a['file']}` — {a['title']}" for a in adrs) or "(none yet)"
    blocks = [("Existing ADRs", listed)]
    session = (
        "Decide whether the decision above passes all three ADR tests: hard to "
        "reverse, surprising without context, and the result of a real trade-off. "
        f"If it passes, write the ADR at `{suggested}` using the template: title "
        "plus 1–3 sentences covering context, decision, and why. If it fails a "
        "test, say which test fails and do not write the file. Ask frontier "
        "questions first if you need details. The next ADR number is "
        f"{next_num}."
    )
    prompt = assemble_prompt(
        "Domain modeling: ADR",
        project,
        meta,
        "domain-modeling",
        "ADR.md",
        blocks,
        session,
    )
    return prompt, suggested


def build_spec_prompt(project: Path, idea: str, feature: str) -> tuple:
    idea = (idea or "").strip()
    feature = (feature or "").strip()
    if feature:
        if not valid_slug(feature):
            if idea:
                feature = slugify(feature)
            else:
                raise FlowError(
                    "Feature must be a slug like teleprompter (lowercase letters, digits, hyphens)."
                )
        slug = feature
        title = idea[:80].strip() if idea else title_from_slug(slug)
    elif idea:
        slug = slugify(idea)
        title = idea if len(idea) <= 72 else title_from_slug(slug)
    else:
        raise FlowError(
            "Pass --idea <idea> or --feature <slug> so Flowkit knows what to spec."
        )
    target = f"docs/specs/{slug}.md"
    meta = [f"Feature: {slug}", f"Title: {title}", f"Target file: {target}"]
    if idea:
        meta.append(f"Idea: {idea}")
    blocks = [("Current GLOSSARY.md", read_text(project / "GLOSSARY.md"))]
    session = (
        f"Write the specification at `{target}` from what is already known about "
        f"this feature (idea: {idea or title}). Do not run another interview: "
        "explore only to confirm seams, use glossary terms, respect ADRs, propose "
        "the test seams and confirm them with the user, then write the file with "
        "every template section. Describe behavior and decisions, not ordinary "
        "file paths or code snippets. Keep Out of Scope explicit."
    )
    prompt = assemble_prompt(
        "Write the spec",
        project,
        meta,
        "to-spec",
        "SPEC.md",
        blocks,
        session,
    )
    return prompt, slug, title, target


def build_tickets_prompt(project: Path, feature_arg: str, ref: str) -> tuple:
    specs = list_specs(project)
    raw = (feature_arg or ref or "").strip()
    if raw:
        known = {s["feature"] for s in specs}
        if raw in known:
            feature = raw
        else:
            slugged = slugify(raw)
            feature = slugged if slugged in known else (raw if valid_slug(raw) else slugged)
    else:
        if not specs:
            raise FlowError("No spec found under docs/specs. Run prompt spec first.")
        feature = max(
            specs,
            key=lambda s: ((project / s["file"]).stat().st_mtime, s["feature"]),
        )["feature"]
    spec = next((s for s in specs if s["feature"] == feature), None)
    if spec is None:
        raise FlowError(f"Spec docs/specs/{feature}.md not found. Run prompt spec first.")
    target_dir = f"docs/tickets/{feature}/"
    meta = [f"Feature: {feature}", f"Spec: {spec['file']}", f"Tickets folder: {target_dir}"]
    blocks = [(f"Spec: {spec['file']}", read_text(project / spec["file"]))]
    session = (
        f"Split the spec for `{feature}` into user-approved, agent-sized vertical "
        "tracer-bullet tickets as the skill describes. Put prefactoring first, "
        "state which tickets block each ticket, and quiz the user on scope and "
        "blocked-by edges before writing files. Write one file per ticket at "
        f"`{target_dir}NN-slug.md` using the template with **Status:** "
        "ready-for-agent and independently verifiable acceptance criteria. For a "
        "wide mechanical refactor use expand → migrate in blast-radius-sized "
        "batches → contract instead of fake vertical slices. Each ticket must "
        "fit one fresh session (about 150k tokens of context and work); split "
        "anything bigger. Do not start implementation in this step."
    )
    prompt = assemble_prompt(
        "Split the spec into tickets",
        project,
        meta,
        "to-tickets",
        "TICKET.md",
        blocks,
        session,
    )
    return prompt, feature, target_dir


def standards_or_template(project: Path) -> str:
    text = read_text(project / "docs" / "CODING_STANDARDS.md").strip()
    return text or template_text("CODING_STANDARDS.md")


def build_implement_prompt(
    project: Path, ticket: dict, worktree: Path, branch: str, base_ref: str
) -> str:
    spec_path = project / "docs" / "specs" / f"{ticket['feature']}.md"
    spec = read_text(spec_path) if spec_path.is_file() else ""
    meta = [
        f"Ticket: {ticket['id']} — {ticket['title']}",
        f"Feature: {ticket['feature']}",
        f"Worktree: {worktree}",
        f"Branch: {branch}",
        f"Base: {base_ref or '(no base commit found; use git log -p)'}",
        f"Ticket file (main checkout): {ticket['file']}",
        f"Project docs (main checkout): {project}",
    ]
    blocks = [
        (f"Ticket: {ticket['id']}", read_text(project / ticket["file"])),
    ]
    if spec:
        blocks.append((f"Spec: docs/specs/{ticket['feature']}.md", spec))
    blocks.append(("Current GLOSSARY.md", read_text(project / "GLOSSARY.md")))
    blocks.append(("Coding standards: docs/CODING_STANDARDS.md", standards_or_template(project)))
    blocks.append(("PR template: PR.md", template_text("PR.md")))
    diff_cmd = f"git diff {base_ref}...HEAD" if base_ref else "git log -p"
    ticket_cmd = kit_cmd(
        f'ticket set {ticket["id"]} --status review --project "{project}"'
    )
    session = (
        f"You are a fresh implementer for ticket {ticket['id']}. Work ONLY in the "
        f"git worktree `{worktree}` on branch `{branch}`; do not edit the main "
        f"checkout `{project}`. The project docs live in the main checkout and may "
        "not be committed in the worktree yet: the ticket, spec, glossary, and "
        "standards are inlined above, and ADRs are listed in Project context. "
        "Read them first. Build the ticket end to end with TDD at the agreed "
        "seams; run focused checks while you work and the full suite before "
        "handoff; commit your changes on the ticket branch with a clear message. "
        "Do not refactor unrelated code. When checks pass, run the two-axis "
        f"review (Standards + Spec) on `{diff_cmd}` (the commits on this branch "
        "since the base commit above), fix real findings and commit them, then "
        f"set the ticket status to review with `{ticket_cmd}` (or edit "
        f"`{project / ticket['file']}` in the main checkout). Leave Status done "
        "to the human after merge. Keep this session in the smart zone (under "
        "roughly 150k tokens): delegate broad exploration to fresh sub-agents, "
        "and start a new session if the context fills. Record exact check "
        "commands, exit codes, and test counts for the PR body (PR.md template "
        "above). Default effort: medium, also for exploration; high only for "
        "deep work such as debugging, research, performance, or verification; "
        "keep max/ultra reserved."
    )
    return assemble_prompt(
        "Implement the ticket in a fresh worktree session",
        project,
        meta,
        "implement",
        "TICKET.md",
        blocks,
        session,
    )


def build_review_prompt(
    project: Path, ref: str, feature_opt: str, base_opt: str, worktrees_opt=None
) -> dict:
    tickets = load_tickets(project)
    raw = (ref or feature_opt or "").strip()
    ticket = None
    if "/" in raw:
        ticket = resolve_ticket_ref(project, raw, tickets)
        feature = ticket["feature"]
    elif raw:
        feature = raw
    else:
        feature = newest_feature(project)
        if not feature:
            raise FlowError("No spec or tickets found. Run prompt spec or tickets first.")
    spec_path = project / "docs" / "specs" / f"{feature}.md"
    spec = read_text(spec_path) if spec_path.is_file() else ""
    worktree = None
    cwd = project
    top = repo_top(project)
    if ticket and top:
        dest = expected_worktree(top, ticket, worktrees_opt)
        if dest.is_dir():
            worktree = str(dest)
            cwd = dest
    base = review_base(cwd, base_opt)
    stat = diff_stat(cwd, base)
    if ticket:
        report = f"docs/reviews/{feature}-{ticket['number_padded']}.md"
        label = ticket["id"]
    else:
        report = f"docs/reviews/{feature}-integration.md"
        label = feature
    report_abs = project / report
    meta = [f"Feature: {feature}"]
    if ticket:
        meta.append(f"Ticket: {ticket['id']} — {ticket['title']}")
    meta.append(f"Base: {base or '(no base ref found; review the current branch diff)'}")
    meta.append(f"Review folder: {cwd}")
    if worktree:
        meta.append(f"Worktree: {worktree}")
    meta.append(f"Report file (main checkout): {report_abs}")
    blocks = []
    if spec:
        blocks.append((f"Spec: docs/specs/{feature}.md", spec))
    if ticket:
        blocks.append((f"Ticket: {ticket['id']}", read_text(project / ticket["file"])))
    blocks.append(("Coding standards: docs/CODING_STANDARDS.md", standards_or_template(project)))
    if stat:
        blocks.append(("Diff stat", stat))
    blocks.append(("PR template: PR.md", template_text("PR.md")))
    base_cmd = f"git diff {base}...HEAD" if base else "git diff HEAD (or git show for the last commits)"
    session = (
        f"Run the two-axis code review for `{label}` on the diff from the fixed "
        f"point above (`{base_cmd}`), in `{cwd}`. Run deterministic automated "
        "checks first (types, tests, linters, formatter) and record each exact "
        "command, exit code, and test count. Then run the Standards review and "
        "the Spec review separately and in parallel (use two fresh sub-agents "
        "when your CLI supports sub-agents). Report both axes side by side "
        "without blending or reranking them, citing the standard/smell or spec "
        "line for every finding, and state the worst issue on each axis. Then "
        "add the Merge danger section (Door: one-way or two-way; Blast radius) "
        f"and the human triage notes, and write the report to `{report_abs}` "
        "using the template (the main project folder, not the worktree). "
        "Prepare the PR-ready body with the `PR.md` template inlined above: "
        "visual summary, execution evidence, merge danger, rollback, and the "
        "human review note. Do not edit code in this review; findings only."
    )
    prompt = assemble_prompt(
        "Two-axis code review",
        project,
        meta,
        "code-review",
        "REVIEW.md",
        blocks,
        session,
    )
    return {
        "prompt": prompt,
        "feature": feature,
        "ticket": ticket["id"] if ticket else None,
        "file": report,
        "base": base or None,
        "worktree": worktree,
        "summary": f"Review prompt ready for {label}",
        "label": label,
    }


def build_retro_prompt(project: Path, ref: str, feature_opt: str, worktrees_opt=None) -> dict:
    tickets = load_tickets(project)
    raw = (ref or feature_opt or "").strip()
    ticket = None
    if "/" in raw:
        ticket = resolve_ticket_ref(project, raw, tickets)
        feature = ticket["feature"]
    elif raw:
        feature = raw
    else:
        feature = newest_feature(project) or ""
    label = ticket["id"] if ticket else (raw or feature or "session")
    note = f"docs/retros/{today()}-{slugify(label, 40)}.md"
    note_abs = project / note
    spec_path = project / "docs" / "specs" / f"{feature}.md" if feature else None
    spec = read_text(spec_path) if spec_path and spec_path.is_file() else ""
    worktree = None
    cwd = project
    top = repo_top(project)
    if ticket and top:
        dest = expected_worktree(top, ticket, worktrees_opt)
        if dest.is_dir():
            worktree = str(dest)
            cwd = dest
    base = review_base(cwd, None)
    stat = diff_stat(cwd, base)
    meta = [f"Session: {label}"]
    if feature:
        meta.append(f"Feature: {feature}")
    if ticket:
        meta.append(f"Ticket: {ticket['id']} — {ticket['title']}")
    if base:
        meta.append(f"Base: {base}")
    if worktree:
        meta.append(f"Worktree: {worktree}")
    meta.append(f"Retro note file (main checkout): {note_abs}")
    blocks = []
    if spec:
        blocks.append((f"Spec: docs/specs/{feature}.md", spec))
    if ticket:
        blocks.append((f"Ticket: {ticket['id']}", read_text(project / ticket["file"])))
    blocks.append(("Coding standards: docs/CODING_STANDARDS.md", standards_or_template(project)))
    if stat:
        blocks.append(("Diff stat", stat))
    session = (
        "Run a retro on this session, not a code review. Look at the session and "
        "diff for struggles, rank candidate improvements to the agent's "
        "environment, and wait for the user to select one before changing "
        "anything. Route the chosen change by kind: navigation pointer, "
        "deterministic check (lint/type/test/pre-commit/CI), "
        "docs/CODING_STANDARDS.md adjustment, or trim AGENTS.md/CLAUDE.md. Prefer "
        "a check over prose for mechanical rules and never install hooks "
        "automatically. Apply only the selected change, then write a short note "
        f"to `{note_abs}` using the template (struggles, candidates, chosen "
        "change, routed as, files changed; the main project folder, not the "
        "worktree). Do not fix code in this step."
    )
    prompt = assemble_prompt(
        "Retro: improve the agent environment",
        project,
        meta,
        "retro",
        "RETRO.md",
        blocks,
        session,
    )
    return {
        "prompt": prompt,
        "feature": feature or None,
        "ticket": ticket["id"] if ticket else None,
        "file": note,
        "base": base or None,
        "worktree": worktree,
        "summary": f"Retro prompt ready for {label}",
        "label": label,
    }


def build_arch_prompt(project: Path, scope: str) -> dict:
    scope = (scope or "").strip()
    slug = slugify(scope, 32) if scope else "codebase"
    report = f"docs/reviews/arch-{today()}-{slug}.md"
    report_abs = project / report
    meta = [
        f"Scope: {scope or 'whole codebase (recently changed modules first)'}",
        f"Report file (main checkout): {report_abs}",
    ]
    blocks = [("PR template: PR.md", template_text("PR.md"))]
    session = (
        "Run the improve-architecture pass (deep modules) for this project. "
        "Read GLOSSARY.md, docs/adr/, and docs/CODING_STANDARDS.md, then look for "
        "shallow modules whose interface is almost as complex as their "
        "implementation (pass-through wrappers, wide flag-filled signatures, "
        "callers repeating the same recipe, leaked internals, hidden ordering). "
        "Keep context in the smart zone (under roughly 150k tokens): delegate "
        "broad exploration to fresh sub-agents and keep only their findings. "
        f"Write at most three ranked findings to `{report_abs}` using the "
        "ARCH-REVIEW template (module, why shallow, proposed deep interface, "
        "hidden details, tests at the seam, merge danger) and recommend ONE "
        "refactor to do next. Do not edit code in this pass. If this is a "
        "scheduled daily run: open at most one small PR, only after the human "
        "approves a finding, skip when the previous PR is still open, and never "
        "merge. After the human approves one finding, implement it in a fresh "
        "branch or worktree with tests at the new seam, run the automated checks "
        "(types, tests, linters), paste exact commands, exit codes, and test "
        "counts into the PR body using the PR.md template inlined above, and "
        "wait for the human to merge and deploy."
    )
    prompt = assemble_prompt(
        "Improve codebase architecture (deep modules)",
        project,
        meta,
        "improve-architecture",
        "ARCH-REVIEW.md",
        blocks,
        session,
    )
    return {
        "prompt": prompt,
        "file": report,
        "slug": slug,
        "summary": f"Architecture review prompt ready for {slug}",
    }


# -------------------------------------------------------------------- commands


def do_install(project: Path, force: bool):
    installed, skipped = [], []
    if not SKILLS_DIR.is_dir():
        raise FlowError(f"Flowkit skills folder is missing: {SKILLS_DIR}")
    for skill_dir in sorted([d for d in SKILLS_DIR.iterdir() if d.is_dir()], key=lambda d: d.name):
        src = skill_dir / "SKILL.md"
        if not src.is_file():
            continue
        name = skill_dir.name
        dest = project / ".agents" / "skills" / f"flow-{name}" / "SKILL.md"
        relp = proj_rel(project, dest)
        if dest.exists() and not force:
            skipped.append(relp)
            continue
        dest.parent.mkdir(parents=True, exist_ok=True)
        header = (
            f"<!-- Flowkit skill `{name}` (installed from the standalone Flowkit kit). "
            "Project docs: GLOSSARY.md, docs/adr/, docs/specs/, docs/tickets/, "
            "docs/reviews/, docs/retros/, docs/CODING_STANDARDS.md. Run "
            "`flow.py prompt <step>` for a complete kickoff prompt. -->\n\n"
        )
        dest.write_text(header + src.read_text(encoding="utf-8"), encoding="utf-8")
        installed.append(relp)
    return installed, skipped


def cmd_init(args):
    project = project_root(args)
    created, skipped = [], []

    for d in ("docs/adr", "docs/specs", "docs/tickets", "docs/reviews", "docs/retros"):
        (project / d).mkdir(parents=True, exist_ok=True)

    def ensure_file(target: Path, content: str) -> None:
        relp = proj_rel(project, target)
        if target.exists():
            skipped.append(relp)
            return
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
        created.append(relp)

    glossary_tpl = template_text("GLOSSARY.md").replace("<Project>", project.name)
    ensure_file(project / "GLOSSARY.md", glossary_tpl + "\n")
    ensure_file(
        project / "docs" / "CODING_STANDARDS.md",
        template_text("CODING_STANDARDS.md") + "\n",
    )

    agents = project / "AGENTS.md"
    block = template_text("AGENTS-BLOCK.md") + "\n"
    if not agents.exists():
        agents.write_text("# Rules for AI agents\n\n" + block, encoding="utf-8")
        created.append("AGENTS.md")
    else:
        text = read_text(agents)
        if FLOW_START in text and FLOW_END in text:
            skipped.append("AGENTS.md")
        else:
            agents.write_text(text.rstrip("\n") + "\n\n" + block, encoding="utf-8")
            created.append("AGENTS.md (flowkit block)")

    installed, skipped_skills = [], []
    if getattr(args, "install", False):
        installed, skipped_skills = do_install(project, getattr(args, "force", False))

    summary = (
        f"Flowkit docs ready in {project.name} "
        f"(created {len(created)}, skipped {len(skipped)})"
    )
    payload = {
        "ok": True,
        "summary": summary,
        "project": str(project),
        "created": created,
        "skipped": skipped,
        "installed": installed,
        "skipped_skills": skipped_skills,
    }
    human_lines = [summary]
    human_lines += [f"  created  {c}" for c in created]
    human_lines += [f"  skipped  {s}" for s in skipped]
    human_lines += [f"  skill    {i}" for i in installed]
    return payload, "\n".join(human_lines)


def cmd_install(args):
    project = project_root(args)
    installed, skipped = do_install(project, getattr(args, "force", False))
    summary = f"Installed {len(installed)} Flowkit skills ({len(skipped)} skipped)"
    payload = {
        "ok": True,
        "summary": summary,
        "project": str(project),
        "installed": installed,
        "skipped": skipped,
    }
    lines = [summary] + [f"  installed  {i}" for i in installed] + [
        f"  skipped    {s}" for s in skipped
    ]
    return payload, "\n".join(lines)


def cmd_glossary(args):
    project = project_root(args)
    sub = args.glossary_command
    if sub == "add":
        term = (args.term or "").strip()
        definition = (args.definition or "").strip()
        avoid = (args.avoid or "").strip()
        if not term:
            raise FlowError("Give a glossary term: flow.py glossary add <term> --definition TEXT")
        if not definition:
            raise FlowError("Give a definition: --definition TEXT")
        path = project / "GLOSSARY.md"
        if not path.exists():
            path.write_text(
                template_text("GLOSSARY.md").replace("<Project>", project.name) + "\n",
                encoding="utf-8",
            )
        lines = read_text(path).splitlines()
        entry = f"- **{term}**: {definition}" + (f" _Avoid_: {avoid}" if avoid else "")
        found = None
        for i, line in enumerate(lines):
            m = GLOSSARY_TERM_RE.match(line.strip())
            if m and m.group(1).strip().lower() == term.lower():
                found = i
                break
        updated = False
        if found is not None:
            if not args.update:
                raise FlowError(
                    f'Glossary term "{term}" already exists. Use --update to replace it.'
                )
            lines[found] = entry
            updated = True
        else:
            idx = next(
                (i for i, l in enumerate(lines) if l.strip().lower() == "## language"),
                None,
            )
            if idx is None:
                if lines and lines[-1].strip():
                    lines.append("")
                lines += ["## Language", "", entry]
            else:
                j = idx + 1
                while j < len(lines) and not lines[j].strip():
                    j += 1
                while j < len(lines) and GLOSSARY_TERM_RE.match(lines[j].strip()):
                    j += 1
                if j == idx + 1:
                    lines[idx + 1 : idx + 1] = ["", entry]
                else:
                    lines.insert(j, entry)
        path.write_text("\n".join(lines).rstrip("\n") + "\n", encoding="utf-8")
        summary = f"{'Updated' if updated else 'Added'} glossary term {term}"
        payload = {
            "ok": True,
            "summary": summary,
            "term": term,
            "path": "GLOSSARY.md",
            "updated": updated,
        }
        return payload, summary
    terms = parse_glossary(read_text(project / "GLOSSARY.md"))
    summary = f"{len(terms)} glossary terms"
    payload = {"ok": True, "summary": summary, "terms": terms}
    lines = [summary]
    for t in terms:
        avoid = f" (avoid: {t['avoid']})" if t["avoid"] else ""
        lines.append(f"  {t['term']}: {t['definition']}{avoid}")
    return payload, "\n".join(lines)


def cmd_adr(args):
    project = project_root(args)
    sub = args.adr_command
    adrs = list_adrs(project)
    if sub == "new":
        title = (args.title or "").strip()
        if not title:
            raise FlowError("Give an ADR title: flow.py adr new <title>")
        number = max((a["number"] for a in adrs), default=0) + 1
        slug = slugify(title, 40)
        file_rel = f"docs/adr/{number:04d}-{slug}.md"
        target = project / file_rel
        if target.exists():
            raise FlowError(f"ADR already exists: {file_rel}")
        status = (getattr(args, "status", None) or "accepted").strip() or "accepted"
        body = template_text("ADR.md")
        body = body.replace("# <Short title of the decision>", f"# {title}")
        body = body.replace("- Date: <YYYY-MM-DD>", f"- Date: {today()}")
        body = body.replace("- Status: <accepted>", f"- Status: {status}")
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(body + "\n", encoding="utf-8")
        summary = f"Created {file_rel}"
        payload = {
            "ok": True,
            "summary": summary,
            "file": file_rel,
            "number": number,
            "title": title,
        }
        return payload, summary
    summary = f"{len(adrs)} ADRs"
    payload = {"ok": True, "summary": summary, "adrs": adrs}
    lines = [summary] + [f"  {a['file']} — {a['title']}" for a in adrs]
    return payload, "\n".join(lines)


def cmd_spec(args):
    project = project_root(args)
    sub = args.spec_command
    if sub == "new":
        slug = (args.slug or "").strip().lower()
        if not valid_slug(slug):
            raise FlowError(
                "Spec slug must be lowercase letters, digits, and hyphens (for example teleprompter)."
            )
        file_rel = f"docs/specs/{slug}.md"
        target = project / file_rel
        if target.exists():
            raise FlowError(f"Spec already exists: {file_rel}")
        title = (getattr(args, "title", None) or "").strip() or title_from_slug(slug)
        body = template_text("SPEC.md").replace("<Feature title>", title)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(body + "\n", encoding="utf-8")
        summary = f"Created {file_rel}"
        payload = {
            "ok": True,
            "summary": summary,
            "file": file_rel,
            "feature": slug,
            "title": title,
        }
        return payload, summary
    specs = list_specs(project)
    summary = f"{len(specs)} specs"
    payload = {"ok": True, "summary": summary, "specs": specs}
    lines = [summary] + [f"  {s['file']} — {s['title']}" for s in specs]
    return payload, "\n".join(lines)


def cmd_tickets(args):
    project = project_root(args)
    feature = (getattr(args, "feature", None) or "").strip()
    tickets = load_tickets(project)
    specs = list_specs(project)
    features = sorted(
        {t["feature"] for t in tickets} | {s["feature"] for s in specs}
    )
    if feature:
        want = feature if feature in features else slugify(feature)
        tickets = [t for t in tickets if t["feature"] == want]
        features = [f for f in features if f == want]
    frontier = frontier_ids(tickets)
    next_ticket = frontier[0] if frontier else None
    shown = ", ".join(frontier[:6]) + ("…" if len(frontier) > 6 else "")
    summary = f"{len(tickets)} tickets ({len(frontier)} ready" + (
        f", frontier: {shown})" if frontier else ")"
    )
    features_list = []
    for feat in features:
        spec = next((s["file"] for s in specs if s["feature"] == feat), None)
        features_list.append(
            {
                "feature": feat,
                "spec": spec,
                "tickets": [t for t in tickets if t["feature"] == feat],
            }
        )
    payload = {
        "ok": True,
        "summary": summary,
        "tickets": tickets,
        "features": features_list,
        "frontier": frontier,
        "next_ticket": next_ticket,
    }
    lines = [summary]
    for t in tickets:
        flag = "ready" if t["ready"] else (
            "blocked by " + ", ".join(t["blocked_by_ids"])
            if t["status"] == "ready-for-agent"
            else t["status"]
        )
        lines.append(f"  {t['id']}  {t['title']}  [{t['status']}] {flag}")
    if next_ticket:
        lines.append(f"next ticket: {next_ticket}")
    return payload, "\n".join(lines)


def cmd_ticket(args):
    project = project_root(args)
    sub = args.ticket_command
    if sub == "add":
        feature = (args.feature or "").strip().lower()
        slug = (args.slug or "").strip().lower()
        title = (args.title or "").strip()
        if not valid_slug(feature):
            raise FlowError(
                "Feature must be a slug like teleprompter (lowercase letters, digits, hyphens)."
            )
        if not valid_slug(slug):
            raise FlowError(
                "Ticket slug must be lowercase letters, digits, and hyphens."
            )
        if not title:
            raise FlowError("Give a ticket title: --title TEXT")
        tdir = project / "docs" / "tickets" / feature
        existing = sorted(tdir.glob("*.md")) if tdir.is_dir() else []
        numbers = []
        for f in existing:
            m = re.match(r"^(\d+)[-_](.+)\.md$", f.name)
            if not m:
                continue
            numbers.append(int(m.group(1)))
            if m.group(2).lower() == slug:
                raise FlowError(f'Ticket slug "{slug}" already exists in {feature}.')
        number = (max(numbers) if numbers else 0) + 1
        num_s = f"{number:02d}"
        file_rel = f"docs/tickets/{feature}/{num_s}-{slug}.md"
        target = project / file_rel
        what = (getattr(args, "what", None) or "").strip() or (
            "<describe end-to-end behavior from the user's perspective>"
        )
        blocked = (getattr(args, "blocked_by", None) or "").strip() or (
            "None (can start immediately)"
        )
        body = template_text("TICKET.md")
        body = body.replace("# <NN>: <Ticket title>", f"# {num_s}: {title}")
        body = body.replace(
            "**What to build:** <end-to-end behavior from the user's perspective>",
            f"**What to build:** {what}",
        )
        body = body.replace(
            "**Blocked by:** <NN, NN | None (can start immediately)>",
            f"**Blocked by:** {blocked}",
        )
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(body + "\n", encoding="utf-8")
        ticket_id = f"{feature}/{num_s}"
        summary = f"Created ticket {ticket_id} ({file_rel})"
        payload = {
            "ok": True,
            "summary": summary,
            "ticket": ticket_id,
            "file": file_rel,
        }
        return payload, summary
    ticket = resolve_ticket_ref(project, args.ref)
    status = (args.status or "").strip().lower()
    set_ticket_status(project, ticket, status)
    summary = f"{ticket['id']} → {status}"
    payload = {
        "ok": True,
        "summary": summary,
        "ticket": ticket["id"],
        "status": status,
        "file": ticket["file"],
    }
    return payload, summary


def cmd_status(args):
    project = project_root(args)
    glossary_path = project / "GLOSSARY.md"
    glossary_exists = glossary_path.is_file()
    terms = parse_glossary(read_text(glossary_path)) if glossary_exists else []
    adrs = list_adrs(project)
    specs = list_specs(project)
    tickets = load_tickets(project)
    frontier = frontier_ids(tickets)
    features = sorted({t["feature"] for t in tickets} | {s["feature"] for s in specs})
    features_list = []
    for feat in features:
        spec = next((s["file"] for s in specs if s["feature"] == feat), None)
        features_list.append(
            {
                "feature": feat,
                "spec": spec,
                "tickets": [t for t in tickets if t["feature"] == feat],
            }
        )
    ready = sum(1 for t in tickets if t["ready"])
    summary = (
        f"{len(terms)} glossary terms · {len(adrs)} ADRs · {len(specs)} specs · "
        f"{len(tickets)} tickets ({ready} ready)"
    )
    payload = {
        "ok": True,
        "summary": summary,
        "project": str(project),
        "glossary": {
            "path": "GLOSSARY.md",
            "exists": glossary_exists,
            "terms": [t["term"] for t in terms],
        },
        "adrs": adrs,
        "specs": specs,
        "features": features_list,
        "frontier": frontier,
        "next_ticket": frontier[0] if frontier else None,
    }
    lines = [summary, f"project: {project}"]
    if terms:
        lines.append("glossary: " + ", ".join(t["term"] for t in terms))
    for a in adrs:
        lines.append(f"adr: {a['file']} — {a['title']}")
    for s in specs:
        lines.append(f"spec: {s['file']} — {s['title']}")
    for t in tickets:
        lines.append(
            f"ticket: {t['id']} [{t['status']}] {'ready' if t['ready'] else 'not ready'} — {t['title']}"
        )
    if frontier:
        lines.append("frontier: " + ", ".join(frontier))
    else:
        lines.append("frontier: (none)")
    if frontier:
        lines.append(f"next ticket: {frontier[0]}")
    return payload, "\n".join(lines)


def cmd_prompt(args):
    project = project_root(args)
    require_init(project)
    step = args.step
    idea = (getattr(args, "idea", None) or "").strip()
    feature_arg = (getattr(args, "feature", None) or "").strip()
    ref = (getattr(args, "ref", None) or "").strip()
    if step == "grill":
        prompt = build_grill_prompt(project, idea)
        summary = "Grill prompt ready"
        payload = {
            "ok": True,
            "summary": summary,
            "step": "grill",
            "prompt": prompt,
            "feature": None,
            "ticket": None,
            "file": None,
        }
    elif step == "glossary":
        prompt = build_glossary_prompt(project, idea)
        summary = "Glossary prompt ready"
        payload = {
            "ok": True,
            "summary": summary,
            "step": "glossary",
            "prompt": prompt,
            "feature": None,
            "ticket": None,
            "file": "GLOSSARY.md",
        }
    elif step == "adr":
        prompt, suggested = build_adr_prompt(project, idea)
        summary = f"ADR prompt ready (next {suggested})"
        payload = {
            "ok": True,
            "summary": summary,
            "step": "adr",
            "prompt": prompt,
            "feature": None,
            "ticket": None,
            "file": suggested,
        }
    elif step == "spec":
        prompt, slug, title, target = build_spec_prompt(project, idea, feature_arg)
        summary = f"Spec prompt ready for {slug} ({target})"
        payload = {
            "ok": True,
            "summary": summary,
            "step": "spec",
            "prompt": prompt,
            "feature": slug,
            "title": title,
            "file": target,
            "ticket": None,
        }
    elif step == "tickets":
        prompt, feature, target_dir = build_tickets_prompt(project, feature_arg, ref)
        summary = f"Tickets prompt ready for {feature}"
        payload = {
            "ok": True,
            "summary": summary,
            "step": "tickets",
            "prompt": prompt,
            "feature": feature,
            "ticket": None,
            "file": target_dir,
        }
    elif step == "review":
        info = build_review_prompt(
            project,
            ref,
            feature_arg,
            getattr(args, "base", None),
            getattr(args, "worktrees", None),
        )
        summary = info.pop("summary")
        info.pop("label", None)
        payload = {"ok": True, "summary": summary, "step": "review", **info}
    elif step == "retro":
        info = build_retro_prompt(
            project, ref, feature_arg, getattr(args, "worktrees", None)
        )
        summary = info.pop("summary")
        info.pop("label", None)
        payload = {"ok": True, "summary": summary, "step": "retro", **info}
    elif step == "arch":
        info = build_arch_prompt(project, idea)
        summary = info.pop("summary")
        info.pop("slug", None)
        payload = {
            "ok": True,
            "summary": summary,
            "step": "arch",
            "feature": None,
            "ticket": None,
            **info,
        }
    else:
        raise FlowError(
            f"Unknown prompt step '{step}'. Use one of: {', '.join(PROMPT_STEPS)}."
        )
    return payload, payload["prompt"]


def cmd_implement(args):
    project = project_root(args)
    require_init(project)
    ticket, tickets = pick_implement_ticket(project, getattr(args, "target", None) or "")
    top = repo_top(project)
    if top is None:
        raise FlowError(
            "Flowkit implement needs a git repository so each ticket gets a fresh worktree."
        )
    branch = ticket_branch(ticket)
    dest = expected_worktree(top, ticket, getattr(args, "worktrees", None))
    base_arg = (getattr(args, "base", None) or "").strip()
    force = bool(getattr(args, "force", False))
    reused = False
    if dest.exists():
        if dest.is_dir() and (dest / ".git").exists():
            reused = True
        else:
            raise FlowError(
                f"Worktree path already exists and is not a git worktree: {dest}"
            )
    # Check the ticket state before reusing a worktree too, so a done or
    # blocked ticket is never reopened through an old worktree.
    by_id = {t["id"]: t for t in tickets}
    blocked = [
        bid
        for bid in ticket["blocked_by_ids"]
        if bid not in by_id or by_id[bid]["status"] != "done"
    ]
    if blocked and not force:
        raise FlowError(
            f"Ticket {ticket['id']} is blocked by {', '.join(blocked)} (not done). "
            "Finish them first or pass --force."
        )
    if ticket["status"] == "done" and not force:
        raise FlowError(
            f"Ticket {ticket['id']} is done. Pass --force to implement it again."
        )
    if ticket["status"] not in ("ready-for-agent", "in-progress") and not force:
        raise FlowError(
            f"Ticket {ticket['id']} is {ticket['status']}, not ready-for-agent. "
            "Pass --force to implement it anyway."
        )
    if not reused:
        try:
            dest.parent.mkdir(parents=True, exist_ok=True)
        except OSError as exc:
            raise FlowError(f"could not create worktree folder {dest.parent}: {exc}")
        if git_ok(top, ["rev-parse", "--verify", "--quiet", f"refs/heads/{branch}"]):
            # `worktree rm` keeps the branch: attach the new worktree to it so a
            # retry works without raw git commands.
            r = run_git(["worktree", "add", str(dest), branch], top)
        else:
            r = run_git(
                ["worktree", "add", "-b", branch, str(dest), base_arg or "HEAD"], top
            )
        if r.returncode != 0:
            detail = (r.stderr or r.stdout or "").strip()
            raise FlowError(f"Could not create worktree: {detail}")
    if ticket["status"] != "in-progress":
        set_ticket_status(project, ticket, "in-progress")
    worktree = dest.resolve() if dest.exists() else dest
    base_sha = resolve_commit_base(worktree, base_arg)
    prompt = build_implement_prompt(project, ticket, worktree, branch, base_sha)
    if reused:
        summary = (
            f"Reusing worktree for {ticket['id']} at {worktree} (branch {branch})"
        )
    else:
        summary = f"Worktree ready for {ticket['id']} at {worktree} (branch {branch})"
    payload = {
        "ok": True,
        "summary": summary,
        "ticket": ticket["id"],
        "feature": ticket["feature"],
        "title": ticket["title"],
        "slug": ticket["slug"],
        "worktree": str(worktree),
        "branch": branch,
        "status": ticket["status"],
        "reused": reused,
        "prompt": prompt,
        "file": ticket["file"],
    }
    human = "\n".join(
        [
            f"ticket: {ticket['id']} — {ticket['title']}",
            f"worktree: {worktree}",
            f"branch: {branch}",
            f"status: {ticket['status']}",
            "",
            "Start a fresh agent session in the worktree folder and use this prompt:",
            "",
            prompt,
        ]
    )
    return payload, human


def cmd_worktree(args):
    project = project_root(args)
    sub = args.worktree_command
    if sub != "rm":
        raise FlowError("usage: flow.py worktree rm <feature>/<ticket> [--force]")
    ticket = resolve_ticket_ref(project, args.ref)
    top = repo_top(project)
    if top is None:
        raise FlowError(
            "Flowkit worktrees need a git repository; this project is not a git repo."
        )
    dest = expected_worktree(top, ticket, getattr(args, "worktrees", None))
    if not dest.exists():
        raise FlowError(f"No worktree for {ticket['id']} (expected {dest}).")
    git_args = ["worktree", "remove"]
    if getattr(args, "force", False):
        git_args.append("--force")
    git_args.append(str(dest))
    r = run_git(git_args, top)
    if r.returncode != 0:
        detail = (r.stderr or r.stdout or "").strip()
        raise FlowError(f"Could not remove worktree: {detail}")
    summary = f"Removed worktree {dest}"
    payload = {
        "ok": True,
        "summary": summary,
        "ticket": ticket["id"],
        "worktree": str(dest),
    }
    return payload, summary


# ------------------------------------------------------------------------ cli


def build_parser() -> argparse.ArgumentParser:
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument(
        "--project",
        default=argparse.SUPPRESS,
        help="Project folder (default: current folder)",
    )
    common.add_argument(
        "--json",
        action="store_true",
        default=argparse.SUPPRESS,
        help="Print one JSON object on stdout",
    )

    parser = argparse.ArgumentParser(
        prog="flow.py",
        description="Flowkit: grill, glossary, ADRs, spec, tickets, fresh-session "
        "worktree implement, two-axis review, retro, architecture pass.",
        parents=[common],
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_init = sub.add_parser("init", parents=[common], help="Create the Flowkit docs")
    p_init.add_argument("--install", action="store_true", help="Also install skills")
    p_init.add_argument("--force", action="store_true", help="Overwrite installed skills")
    p_init.set_defaults(func=cmd_init)

    p_install = sub.add_parser("install", parents=[common], help="Install skills into .agents/skills")
    p_install.add_argument("--force", action="store_true", help="Overwrite installed skills")
    p_install.set_defaults(func=cmd_install)

    p_status = sub.add_parser("status", parents=[common], help="Show workflow state")
    p_status.set_defaults(func=cmd_status)

    p_gl = sub.add_parser("glossary", parents=[common], help="Read or edit GLOSSARY.md")
    gsub = p_gl.add_subparsers(dest="glossary_command", required=True)
    g_add = gsub.add_parser("add", parents=[common], help="Add or update a glossary term")
    g_add.add_argument("term")
    g_add.add_argument("--definition", required=True)
    g_add.add_argument("--avoid", default="")
    g_add.add_argument("--update", action="store_true")
    g_add.set_defaults(func=cmd_glossary)
    g_list = gsub.add_parser("list", parents=[common], help="List glossary terms")
    g_list.set_defaults(func=cmd_glossary)

    p_adr = sub.add_parser("adr", parents=[common], help="Architectural decision records")
    asub = p_adr.add_subparsers(dest="adr_command", required=True)
    a_new = asub.add_parser("new", parents=[common], help="Create the next numbered ADR")
    a_new.add_argument("title")
    a_new.add_argument("--status", default="accepted")
    a_new.set_defaults(func=cmd_adr)
    a_list = asub.add_parser("list", parents=[common], help="List ADRs")
    a_list.set_defaults(func=cmd_adr)

    p_spec = sub.add_parser("spec", parents=[common], help="Specifications under docs/specs")
    ssub = p_spec.add_subparsers(dest="spec_command", required=True)
    s_new = ssub.add_parser("new", parents=[common], help="Create a spec file from the template")
    s_new.add_argument("slug")
    s_new.add_argument("--title", default="")
    s_new.set_defaults(func=cmd_spec)
    s_list = ssub.add_parser("list", parents=[common], help="List specs")
    s_list.set_defaults(func=cmd_spec)

    p_tickets = sub.add_parser("tickets", parents=[common], help="List tickets and the ready frontier")
    p_tickets.add_argument("--feature", default="")
    p_tickets.set_defaults(func=cmd_tickets)

    p_ticket = sub.add_parser("ticket", parents=[common], help="Add or update a ticket")
    tsub = p_ticket.add_subparsers(dest="ticket_command", required=True)
    t_add = tsub.add_parser("add", parents=[common], help="Create a ticket file")
    t_add.add_argument("feature")
    t_add.add_argument("slug")
    t_add.add_argument("--title", required=True)
    t_add.add_argument("--what", default="")
    t_add.add_argument("--blocked-by", default="")
    t_add.set_defaults(func=cmd_ticket)
    t_set = tsub.add_parser("set", parents=[common], help="Set a ticket status")
    t_set.add_argument("ref", help="<feature>/<NN>")
    t_set.add_argument("--status", required=True)
    t_set.set_defaults(func=cmd_ticket)

    p_prompt = sub.add_parser("prompt", parents=[common], help="Build a kickoff prompt for a step")
    p_prompt.add_argument("step", choices=PROMPT_STEPS)
    p_prompt.add_argument("ref", nargs="?", help="Feature or feature/ticket (review, retro)")
    p_prompt.add_argument("--idea", default="")
    p_prompt.add_argument("--feature", default="")
    p_prompt.add_argument("--base", default="")
    p_prompt.add_argument("--worktrees", default="")
    p_prompt.set_defaults(func=cmd_prompt)

    p_impl = sub.add_parser(
        "implement", parents=[common], help="Make a fresh worktree for a ticket and print its prompt"
    )
    p_impl.add_argument("target", nargs="?", help="feature, feature/NN, or omitted for next ready")
    p_impl.add_argument("--force", action="store_true")
    p_impl.add_argument("--base", default="")
    p_impl.add_argument("--worktrees", default="")
    p_impl.set_defaults(func=cmd_implement)

    p_wt = sub.add_parser("worktree", parents=[common], help="Manage ticket worktrees")
    wsub = p_wt.add_subparsers(dest="worktree_command", required=True)
    w_rm = wsub.add_parser("rm", parents=[common], help="Remove a clean ticket worktree")
    w_rm.add_argument("ref")
    w_rm.add_argument("--force", action="store_true")
    w_rm.add_argument("--worktrees", default="")
    w_rm.set_defaults(func=cmd_worktree)

    return parser


def main(argv=None) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    parser = build_parser()
    if not argv:
        parser.print_help()
        return 0
    args = parser.parse_args(argv)
    as_json = bool(getattr(args, "json", False))
    try:
        payload, human = args.func(args)
    except FlowError as exc:
        if as_json:
            print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False))
        else:
            print(f"flow: {exc}", file=sys.stderr)
        return 1
    if as_json:
        print(json.dumps(payload, ensure_ascii=False))
    else:
        print(human)
    return 0


if __name__ == "__main__":
    sys.exit(main())
