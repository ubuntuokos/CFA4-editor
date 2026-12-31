# Skill Manager

Tools → Skill Manager… in the Qt GUI (`skill.*` commands). It imports agent skills, checks and scans them, and makes
them available to agents only after a person activates them. The code is a pinned copy from `CFA4-AI_modules`
(`scripts/dev/vendor_skills.py`); change it there.

## What it needs

- **Audit database.** Every changing action is written to the CFA4 audit log first. Without it the action is refused
  (`AUDIT_UNAVAILABLE`). Create a PostgreSQL database, apply the schema and start CFA4 with the connection string:

  ```bash
  export CFA4_DB_CONNINFO="dbname=cfa4_audit"
  PYTHONPATH=/usr/lib/cfa4/python python3 -c 'import os, psycopg
  from cfa4_audit.migrate import install
  with psycopg.connect(os.environ["CFA4_DB_CONNINFO"], autocommit=True) as conn:
      install(conn)'
  ```

- **Scanner.** NVIDIA SkillSpector is not part of the package. Without it the quality gate answers `REVIEW`, and a
  skill in `REVIEW` cannot be activated. Install the pinned version yourself (needs `git` and `python3-venv`, downloads
  from GitHub and PyPI):

  ```bash
  bash /usr/lib/cfa4/skills/install-scanner
  ```

  In a checkout: `bash scripts/dev/install-skillspector.sh`.

## Who may do what

`skill.activate`, `skill.release`, `skill.delete` and `skill.harness.install` are `human_only` (ADR 0017): only the
window's own buttons run them, after a confirmation. MCP, the CLI and the control channel refuse them.

Skills are stored under `$CFA4_SKILLS_HOME` (default: `~/.local/share/cfa4/skills`).
