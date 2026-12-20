#!/usr/bin/env python3
"""Unit tests for flowkit/flow.py (stdlib unittest, temp folders only)."""
from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.dont_write_bytecode = True
KIT_DIR = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("flowkit_cli", KIT_DIR / "flow.py")
flow = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(flow)


def run(project, *args, json_mode=True):
    argv = list(args)
    if project is not None:
        argv += ["--project", str(project)]
    if json_mode:
        argv.append("--json")
    buf = io.StringIO()
    err = io.StringIO()
    with contextlib.redirect_stdout(buf), contextlib.redirect_stderr(err):
        code = flow.main(argv)
    out = buf.getvalue()
    if json_mode:
        try:
            data = json.loads(out)
        except json.JSONDecodeError as exc:  # pragma: no cover - debugging aid
            raise AssertionError(f"not JSON ({exc}): {out!r} stderr={err.getvalue()!r}")
        return code, data
    return code, out


def make_project(tmp: str) -> Path:
    project = Path(tmp) / "demo-app"
    project.mkdir()
    return project


def make_git_repo(tmp: str) -> Path:
    project = make_project(tmp)
    subprocess.run(["git", "init", "-q"], cwd=project, check=True)
    subprocess.run(
        ["git", "config", "user.email", "flowkit@example.test"], cwd=project, check=True
    )
    subprocess.run(
        ["git", "config", "user.name", "Flowkit Test"], cwd=project, check=True
    )
    (project / "README.md").write_text("# Demo\n", encoding="utf-8")
    subprocess.run(["git", "add", "-A"], cwd=project, check=True)
    subprocess.run(["git", "commit", "-q", "-m", "init"], cwd=project, check=True)
    return project


def commit_all(project: Path, message: str) -> None:
    subprocess.run(["git", "add", "-A"], cwd=project, check=True)
    subprocess.run(["git", "commit", "-q", "-m", message], cwd=project, check=True)


class InitAndInstallTests(unittest.TestCase):
    def test_init_creates_docs_and_agents_block(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            (project / "AGENTS.md").write_text("# My rules\n\nKeep me.\n", encoding="utf-8")
            code, data = run(project, "init")
            self.assertEqual(code, 0, data)
            self.assertTrue(data["ok"])
            self.assertIn("GLOSSARY.md", data["created"])
            self.assertTrue((project / "GLOSSARY.md").is_file())
            self.assertTrue((project / "docs" / "CODING_STANDARDS.md").is_file())
            for d in ("adr", "specs", "tickets", "reviews", "retros"):
                self.assertTrue((project / "docs" / d).is_dir(), d)
            agents = (project / "AGENTS.md").read_text(encoding="utf-8")
            self.assertIn("Keep me.", agents)
            self.assertEqual(agents.count(flow.FLOW_START), 1)
            self.assertEqual(agents.count(flow.FLOW_END), 1)
            self.assertNotIn("flowkit placeholder", agents)
            glossary = (project / "GLOSSARY.md").read_text(encoding="utf-8")
            self.assertIn("# demo-app glossary", glossary)

    def test_init_is_idempotent_and_never_overwrites(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            (project / "GLOSSARY.md").write_text(
                "# demo-app glossary\n\n## Language\n\n- **Widget**: A thing.\n",
                encoding="utf-8",
            )
            code, data = run(project, "init")
            self.assertEqual(code, 0, data)
            self.assertIn("GLOSSARY.md", data["skipped"])
            self.assertNotIn("GLOSSARY.md", data["created"])
            self.assertIn("Widget", (project / "GLOSSARY.md").read_text(encoding="utf-8"))
            agents = (project / "AGENTS.md").read_text(encoding="utf-8")
            self.assertEqual(agents.count(flow.FLOW_START), 1)

    def test_install_copies_skills_skips_existing_and_force_overwrites(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            code, data = run(project, "install")
            self.assertEqual(code, 0, data)
            self.assertEqual(len(data["installed"]), 9)
            installed = project / ".agents" / "skills" / "flow-grill-with-docs" / "SKILL.md"
            self.assertTrue(installed.is_file())
            text = installed.read_text(encoding="utf-8")
            self.assertIn("Flowkit skill", text)
            self.assertIn("Grill with docs", text)
            arch = project / ".agents" / "skills" / "flow-improve-architecture" / "SKILL.md"
            self.assertTrue(arch.is_file())
            self.assertIn("deep module", arch.read_text(encoding="utf-8").lower())
            installed.write_text("edited", encoding="utf-8")
            code, data = run(project, "install")
            self.assertEqual(len(data["installed"]), 0)
            self.assertEqual(len(data["skipped"]), 9)
            self.assertEqual(installed.read_text(encoding="utf-8"), "edited")
            code, data = run(project, "install", "--force")
            self.assertEqual(len(data["installed"]), 9)
            self.assertNotEqual(installed.read_text(encoding="utf-8"), "edited")

    def test_init_install_runs_install(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            code, data = run(project, "init", "--install")
            self.assertEqual(code, 0, data)
            self.assertEqual(len(data["installed"]), 9)
            self.assertTrue(
                (project / ".agents" / "skills" / "flow-retro" / "SKILL.md").is_file()
            )
            self.assertTrue(
                (
                    project
                    / ".agents"
                    / "skills"
                    / "flow-improve-architecture"
                    / "SKILL.md"
                ).is_file()
            )


class DocTests(unittest.TestCase):
    def test_glossary_add_list_duplicate_update(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            code, data = run(
                project, "glossary", "add", "Teleprompter",
                "--definition", "The scrolling script view.", "--avoid", "prompt view",
            )
            self.assertEqual(code, 0, data)
            self.assertFalse(data["updated"])
            code, data = run(
                project, "glossary", "add", "teleprompter", "--definition", "Second."
            )
            self.assertEqual(code, 1)
            self.assertFalse(data["ok"])
            self.assertIn("already exists", data["error"])
            code, data = run(
                project, "glossary", "add", "teleprompter", "--definition", "Scrolling script view.",
                "--avoid", "prompt view", "--update",
            )
            self.assertEqual(code, 0, data)
            self.assertTrue(data["updated"])
            code, data = run(project, "glossary", "list")
            self.assertEqual(code, 0, data)
            self.assertEqual(len(data["terms"]), 1)
            self.assertEqual(data["terms"][0]["term"], "teleprompter")
            self.assertEqual(data["terms"][0]["definition"], "Scrolling script view.")
            self.assertEqual(data["terms"][0]["avoid"], "prompt view")
            # The template comment must not parse as a term.
            with tempfile.TemporaryDirectory() as tmp2:
                fresh = make_project(tmp2)
                run(fresh, "init")
                _code, listed = run(fresh, "glossary", "list")
                self.assertEqual(listed["terms"], [])

    def test_adr_new_numbers_from_0001_and_lists(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            code, data = run(project, "adr", "new", "Use SQLite for segments")
            self.assertEqual(code, 0, data)
            self.assertEqual(data["number"], 1)
            self.assertEqual(data["file"], "docs/adr/0001-use-sqlite-for-segments.md")
            body = (project / data["file"]).read_text(encoding="utf-8")
            self.assertIn("# Use SQLite for segments", body)
            self.assertIn("- Status: accepted", body)
            self.assertIn("- Date: ", body)
            code, data = run(project, "adr", "new", "Second decision")
            self.assertEqual(data["number"], 2)
            self.assertEqual(data["file"], "docs/adr/0002-second-decision.md")
            code, data = run(project, "adr", "list")
            self.assertEqual([a["number"] for a in data["adrs"]], [1, 2])
            self.assertEqual(data["adrs"][0]["title"], "Use SQLite for segments")

    def test_spec_new_validates_and_refuses_duplicates(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            code, data = run(project, "spec", "new", "teleprompter-fixes", "--title", "Teleprompter fixes")
            self.assertEqual(code, 0, data)
            self.assertEqual(data["file"], "docs/specs/teleprompter-fixes.md")
            body = (project / data["file"]).read_text(encoding="utf-8")
            self.assertIn("# Teleprompter fixes", body)
            self.assertIn("## Problem Statement", body)
            self.assertIn("## Out of Scope", body)
            code, data = run(project, "spec", "new", "teleprompter-fixes")
            self.assertEqual(code, 1)
            self.assertIn("already exists", data["error"])
            code, data = run(project, "spec", "new", "Bad Slug!")
            self.assertEqual(code, 1)
            _code, listed = run(project, "spec", "list")
            self.assertEqual([s["feature"] for s in listed["specs"]], ["teleprompter-fixes"])

    def test_bulleted_status_and_blocked_by_are_parsed(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            run(project, "spec", "new", "demo", "--title", "Demo")
            run(project, "ticket", "add", "demo", "one", "--title", "One")
            one = project / "docs" / "tickets" / "demo" / "01-one.md"
            one.write_text(
                one.read_text(encoding="utf-8").replace("**Status:**", "- **Status:**"),
                encoding="utf-8",
            )
            run(project, "ticket", "add", "demo", "two", "--title", "Two", "--blocked-by", "01")
            two = project / "docs" / "tickets" / "demo" / "02-two.md"
            two.write_text(
                two.read_text(encoding="utf-8").replace("**Blocked by:**", "- **Blocked by:**"),
                encoding="utf-8",
            )
            code, data = run(project, "tickets")
            self.assertEqual(code, 0, data)
            self.assertEqual(data["frontier"], ["demo/01"])
            run(project, "ticket", "set", "demo/01", "--status", "done")
            code, data = run(project, "tickets")
            self.assertEqual(data["frontier"], ["demo/02"])

    def test_ticket_add_parse_and_frontier(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            code, data = run(
                project, "ticket", "add", "demo", "first", "--title", "First slice",
                "--what", "Users can see the list.",
            )
            self.assertEqual(code, 0, data)
            self.assertEqual(data["ticket"], "demo/01")
            code, data = run(
                project, "ticket", "add", "demo", "second", "--title", "Second slice",
                "--blocked-by", "01",
            )
            self.assertEqual(data["ticket"], "demo/02")
            code, data = run(project, "tickets")
            self.assertEqual(code, 0, data)
            self.assertEqual(data["next_ticket"], "demo/01")
            self.assertEqual(data["frontier"], ["demo/01"])
            second = [t for t in data["tickets"] if t["id"] == "demo/02"][0]
            self.assertEqual(second["blocked_by"], ["01"])
            self.assertEqual(second["blocked_by_ids"], ["demo/01"])
            self.assertFalse(second["ready"])
            self.assertEqual(second["status"], "ready-for-agent")
            code, data = run(project, "ticket", "set", "demo/01", "--status", "done")
            self.assertEqual(code, 0, data)
            _code, data = run(project, "tickets")
            self.assertEqual(data["frontier"], ["demo/02"])
            self.assertEqual(data["next_ticket"], "demo/02")
            code, data = run(project, "ticket", "set", "demo/01", "--status", "bogus")
            self.assertEqual(code, 1)
            self.assertIn("Unknown status", data["error"])

    def test_status_counts(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            run(project, "glossary", "add", "Scene", "--definition", "One script block.")
            run(project, "adr", "new", "One decision")
            run(project, "spec", "new", "demo")
            run(project, "ticket", "add", "demo", "one", "--title", "One")
            code, data = run(project, "status")
            self.assertEqual(code, 0, data)
            self.assertTrue(data["glossary"]["exists"])
            self.assertEqual(data["glossary"]["terms"], ["Scene"])
            self.assertEqual(len(data["adrs"]), 1)
            self.assertEqual(len(data["specs"]), 1)
            self.assertEqual(data["frontier"], ["demo/01"])
            self.assertEqual(data["next_ticket"], "demo/01")
            self.assertEqual(data["features"][0]["feature"], "demo")


class PromptTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.project = make_project(self._tmp.name)
        run(self.project, "init")
        run(self.project, "glossary", "add", "Teleprompter", "--definition", "The scrolling script view.")
        run(self.project, "spec", "new", "teleprompter-fixes", "--title", "Teleprompter fixes")
        run(self.project, "ticket", "add", "teleprompter-fixes", "scroll", "--title", "Smooth scrolling")
        run(self.project, "ticket", "add", "teleprompter-fixes", "speed", "--title", "Speed control", "--blocked-by", "01")

    def tearDown(self):
        self._tmp.cleanup()

    def test_not_initialized_is_a_clear_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            code, data = run(project, "prompt", "grill")
            self.assertEqual(code, 1)
            self.assertIn("not initialized", data["error"])

    def test_grill_prompt_is_self_contained(self):
        code, data = run(self.project, "prompt", "grill", "--idea", "improve the teleprompter")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["step"], "grill")
        prompt = data["prompt"]
        self.assertTrue(prompt.startswith("# Flowkit: Grill with docs"))
        self.assertIn("## Skill: grill-with-docs", prompt)
        self.assertIn("❓ Q1", prompt)
        self.assertIn("➡️", prompt)
        self.assertIn("improve the teleprompter", prompt)
        self.assertIn("GLOSSARY.md", prompt)
        self.assertIn("Teleprompter", prompt)
        self.assertIn("## This session", prompt)
        self.assertNotIn("flowkit placeholder", prompt)

    def test_glossary_prompt_includes_current_glossary(self):
        code, data = run(self.project, "prompt", "glossary", "--idea", "teleprompter")
        self.assertEqual(code, 0, data)
        self.assertIn("## Skill: domain-modeling", data["prompt"])
        self.assertIn("## Template: GLOSSARY.md", data["prompt"])
        self.assertIn("- **Teleprompter**: The scrolling script view.", data["prompt"])
        self.assertEqual(data["file"], "GLOSSARY.md")

    def test_adr_prompt_suggests_next_numbered_file(self):
        code, data = run(self.project, "prompt", "adr", "--idea", "Store segments in SQLite")
        self.assertEqual(code, 0, data)
        self.assertIn("domain-modeling", data["prompt"])
        self.assertIn("hard to reverse", data["prompt"])
        self.assertEqual(data["file"], "docs/adr/0001-store-segments-in-sqlite.md")
        self.assertIn("## Template: ADR.md", data["prompt"])

    def test_spec_prompt_derives_slug_and_target(self):
        code, data = run(self.project, "prompt", "spec", "--idea", "Teleprompter scrolling fixes")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["feature"], "teleprompter-scrolling-fixes")
        self.assertEqual(data["file"], "docs/specs/teleprompter-scrolling-fixes.md")
        prompt = data["prompt"]
        self.assertIn("## Skill: to-spec", prompt)
        self.assertIn("Do not run another interview", prompt)
        self.assertIn("docs/specs/teleprompter-scrolling-fixes.md", prompt)
        self.assertIn("## Problem Statement", prompt)
        code, data = run(self.project, "prompt", "spec")
        self.assertEqual(code, 1)
        self.assertIn("--idea", data["error"])

    def test_tickets_prompt_inlines_spec(self):
        code, data = run(self.project, "prompt", "tickets", "--feature", "teleprompter-fixes")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["feature"], "teleprompter-fixes")
        prompt = data["prompt"]
        self.assertIn("## Skill: to-tickets", prompt)
        self.assertIn("Teleprompter fixes", prompt)
        self.assertIn("vertical tracer", prompt.lower())
        self.assertIn("150k", prompt)
        # Newest spec is chosen when --feature is omitted.
        code, data = run(self.project, "prompt", "tickets")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["feature"], "teleprompter-fixes")
        code, data = run(self.project, "prompt", "tickets", "--feature", "missing")
        self.assertEqual(code, 1)
        self.assertIn("not found", data["error"])

    def test_review_prompt_two_axes_and_report_path(self):
        code, data = run(self.project, "prompt", "review", "teleprompter-fixes/01")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["ticket"], "teleprompter-fixes/01")
        self.assertEqual(data["file"], "docs/reviews/teleprompter-fixes-01.md")
        prompt = data["prompt"]
        self.assertIn("## Skill: code-review", prompt)
        self.assertIn("Is it built right?", prompt)
        self.assertIn("Is it the right thing?", prompt)
        self.assertIn("Merge danger", prompt)
        self.assertIn("Blast radius", prompt)
        self.assertIn("Automated checks", prompt)
        self.assertIn("PR.md", prompt)
        self.assertIn("Execution evidence", prompt)
        self.assertIn("Teleprompter fixes", prompt)
        self.assertIn("Smooth scrolling", prompt)
        code, data = run(self.project, "prompt", "review", "teleprompter-fixes")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["file"], "docs/reviews/teleprompter-fixes-integration.md")
        self.assertIsNone(data["ticket"])

    def test_arch_prompt_deep_modules_and_pr_template(self):
        code, data = run(self.project, "prompt", "arch", "--idea", "workbench")
        self.assertEqual(code, 0, data)
        self.assertEqual(data["step"], "arch")
        self.assertTrue(data["file"].startswith("docs/reviews/arch-"))
        self.assertTrue(data["file"].endswith("-workbench.md"))
        prompt = data["prompt"]
        self.assertIn("## Skill: improve-architecture", prompt)
        self.assertIn("## Template: ARCH-REVIEW.md", prompt)
        self.assertIn("deep module", prompt.lower())
        self.assertIn("PR.md", prompt)
        self.assertIn("Execution evidence", prompt)
        self.assertIn("merge danger", prompt.lower())
        self.assertIn("at most one small pr", prompt.lower())
        self.assertIn("workbench", prompt.lower())
        # Building a prompt never writes project files.
        self.assertFalse((self.project / data["file"]).exists())
        code, data = run(self.project, "prompt", "arch")
        self.assertEqual(code, 0, data)
        self.assertTrue(data["file"].endswith("-codebase.md"))

    def test_retro_prompt_waits_and_writes_note(self):
        code, data = run(self.project, "prompt", "retro", "teleprompter-fixes/01")
        self.assertEqual(code, 0, data)
        self.assertTrue(data["file"].startswith("docs/retros/"))
        self.assertTrue(data["file"].endswith("-teleprompter-fixes-01.md"))
        prompt = data["prompt"]
        self.assertIn("## Skill: retro", prompt)
        self.assertIn("wait for the user to select", prompt.lower())
        self.assertIn("docs/CODING_STANDARDS.md", prompt)
        self.assertIn("retro note", prompt.lower())

    def test_prompt_human_output_is_the_prompt_itself(self):
        code, out = run(self.project, "prompt", "grill", "--idea", "x", json_mode=False)
        self.assertEqual(code, 0)
        self.assertTrue(out.startswith("# Flowkit: Grill with docs"))

    def test_unknown_step_is_rejected(self):
        # `implement` is its own command, not a prompt step: argparse prints
        # usage and exits 2.
        with contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit) as ctx:
                flow.main(["prompt", "implement", "--project", str(self.project), "--json"])
        self.assertNotEqual(ctx.exception.code, 0)


@unittest.skipUnless(shutil.which("git"), "git is required for worktree tests")
class ImplementTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.project = make_git_repo(self._tmp.name)
        run(self.project, "init")
        run(self.project, "spec", "new", "demo", "--title", "Demo feature")
        run(self.project, "ticket", "add", "demo", "first", "--title", "First slice", "--what", "Users see the list.")
        run(self.project, "ticket", "add", "demo", "second", "--title", "Second slice", "--blocked-by", "01")
        commit_all(self.project, "flowkit docs and tickets")
        self.worktrees = Path(self._tmp.name) / "wt"

    def tearDown(self):
        self._tmp.cleanup()

    def test_implement_creates_worktree_marks_in_progress_and_reuses(self):
        base = subprocess.run(
            ["git", "-C", str(self.project), "rev-parse", "HEAD"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()
        code, data = run(
            self.project, "implement", "--worktrees", str(self.worktrees)
        )
        self.assertEqual(code, 0, data)
        self.assertEqual(data["ticket"], "demo/01")
        self.assertFalse(data["reused"])
        self.assertEqual(data["branch"], "flow/demo-01")
        self.assertEqual(data["status"], "in-progress")
        wt = Path(data["worktree"])
        self.assertTrue((wt / ".git").exists())
        self.assertEqual(wt.parent, self.worktrees.resolve())
        self.assertTrue(wt.name.endswith("-demo-01-first"))
        # The ticket is now in-progress, so the next ready one is demo/02 only
        # after demo/01 is done.
        _code, listed = run(self.project, "tickets")
        self.assertEqual(listed["frontier"], [])
        ticket_text = (self.project / "docs" / "tickets" / "demo" / "01-first.md").read_text(encoding="utf-8")
        self.assertIn("**Status:** in-progress", ticket_text)
        prompt = data["prompt"]
        self.assertIn("## Skill: implement", prompt)
        self.assertIn("Users see the list.", prompt)
        self.assertIn("Demo feature", prompt)
        self.assertIn(str(wt.resolve()), prompt)
        self.assertIn("flow/demo-01", prompt)
        self.assertIn("two-axis", prompt.lower())
        self.assertIn("smart zone", prompt.lower())
        self.assertIn("PR.md", prompt)
        self.assertIn(f"git diff {base}...HEAD", prompt)
        self.assertNotIn("git diff HEAD...HEAD", prompt)
        self.assertIn("ticket set demo/01 --status review", prompt)
        self.assertIn(f'"{Path(flow.__file__).resolve()}" ticket set', prompt)
        # Second call reuses the same worktree.
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        self.assertTrue(data["reused"])
        self.assertEqual(Path(data["worktree"]), wt.resolve())

    def test_blocked_ticket_is_refused_until_blocker_is_done(self):
        code, data = run(self.project, "implement", "demo/02", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 1)
        self.assertFalse(data["ok"])
        self.assertIn("blocked by demo/01", data["error"])
        run(self.project, "ticket", "set", "demo/01", "--status", "done")
        code, data = run(self.project, "implement", "demo/02", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        self.assertEqual(data["ticket"], "demo/02")
        # Forcing a blocked ticket works only with --force.
        run(self.project, "ticket", "set", "demo/02", "--status", "ready-for-agent")
        code, data = run(
            self.project, "implement", "demo/02", "--worktrees", str(self.worktrees), "--force"
        )
        self.assertEqual(code, 0, data)

    def test_implement_needs_git_repo(self):
        with tempfile.TemporaryDirectory() as tmp:
            project = make_project(tmp)
            run(project, "init")
            run(project, "ticket", "add", "demo", "one", "--title", "One")
            code, data = run(project, "implement")
            self.assertEqual(code, 1)
            self.assertIn("git repository", data["error"])

    def test_implement_no_ready_ticket(self):
        run(self.project, "ticket", "set", "demo/01", "--status", "done")
        # demo/02 is now ready; mark it blocked to leave no frontier.
        run(self.project, "ticket", "set", "demo/02", "--status", "blocked")
        code, data = run(self.project, "implement", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 1)
        self.assertIn("No ready ticket", data["error"])

    def test_review_uses_ticket_worktree_and_diff_stat(self):
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        wt = Path(data["worktree"])
        (wt / "feature.txt").write_text("hello\n", encoding="utf-8")
        subprocess.run(["git", "add", "-A"], cwd=wt, check=True)
        subprocess.run(["git", "commit", "-q", "-m", "ticket work"], cwd=wt, check=True)
        code, data = run(
            self.project, "prompt", "review", "demo/01", "--worktrees", str(self.worktrees)
        )
        self.assertEqual(code, 0, data)
        self.assertEqual(data["worktree"], str(wt.resolve()))
        self.assertIn("feature.txt", data["prompt"])
        self.assertIsNotNone(data["base"])
        self.assertIn("Demo feature", data["prompt"])
        self.assertIn("First slice", data["prompt"])
        report_abs = str(self.project.resolve() / "docs" / "reviews" / "demo-01.md")
        self.assertIn(report_abs, data["prompt"])

    def test_implement_after_worktree_rm_reattaches_existing_branch(self):
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        wt = Path(data["worktree"])
        code, data = run(
            self.project, "worktree", "rm", "demo/01", "--worktrees", str(self.worktrees)
        )
        self.assertEqual(code, 0, data)
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        self.assertEqual(data["branch"], "flow/demo-01")
        self.assertEqual(Path(data["worktree"]), wt.resolve())
        self.assertTrue((wt / ".git").exists())
        self.assertEqual(data["status"], "in-progress")

    def test_reusing_done_ticket_is_refused_unless_forced(self):
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        run(self.project, "ticket", "set", "demo/01", "--status", "done")
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 1, data)
        self.assertIn("done", data["error"])
        code, data = run(
            self.project, "implement", "demo/01", "--worktrees", str(self.worktrees), "--force"
        )
        self.assertEqual(code, 0, data)
        self.assertTrue(data["reused"])
        self.assertEqual(data["status"], "in-progress")

    def test_retro_uses_ticket_worktree_and_writes_in_project(self):
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        self.assertEqual(code, 0, data)
        wt = Path(data["worktree"])
        code, data = run(
            self.project, "prompt", "retro", "demo/01", "--worktrees", str(self.worktrees)
        )
        self.assertEqual(code, 0, data)
        self.assertEqual(data["worktree"], str(wt.resolve()))
        self.assertIn(str(self.project.resolve() / data["file"]), data["prompt"])

    def test_worktree_rm_removes_clean_worktree(self):
        code, data = run(self.project, "implement", "demo/01", "--worktrees", str(self.worktrees))
        wt = Path(data["worktree"])
        self.assertTrue(wt.is_dir())
        code, data = run(
            self.project, "worktree", "rm", "demo/01", "--worktrees", str(self.worktrees)
        )
        self.assertEqual(code, 0, data)
        self.assertFalse(wt.exists())
        code, data = run(
            self.project, "worktree", "rm", "demo/01", "--worktrees", str(self.worktrees)
        )
        self.assertEqual(code, 1)
        self.assertIn("No worktree", data["error"])

    def test_implement_prompt_json_shape_for_human_mode(self):
        code, out = run(
            self.project, "implement", "--worktrees", str(self.worktrees), json_mode=False
        )
        self.assertEqual(code, 0)
        self.assertIn("ticket: demo/01", out)
        self.assertIn("worktree: ", out)
        self.assertIn("branch: flow/demo-01", out)
        self.assertIn("# Flowkit: Implement the ticket", out)


if __name__ == "__main__":
    unittest.main(verbosity=2)
