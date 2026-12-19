"""Search (G2-07, SE-1): text search configurations, accent-folding helper, generated search vectors with GIN and trigram indexes, saved searches.

Revision ID: 0008
Revises: 0007
"""

from __future__ import annotations

from alembic import op

revision = "0008"
down_revision = "0007"
branch_labels = None
depends_on = None

# table -> (weighted source expressions); the code-like column is A, names and titles B, long text C (G2-07 section 3)
_VECTORS: dict[str, tuple[tuple[str, str, str], ...]] = {
    # (column, weight, configs): configs "c" = backlot_fold, "t" = backlot_hu, backlot_en and backlot_fold
    "production": (("code", "A", "c"), ("title", "B", "t"), ("description", "C", "t")),
    "organization": (("name", "B", "t"), ("legal_name", "B", "t"), ("notes", "C", "t")),
    "production_entity": (("code", "A", "c"), ("name", "B", "t"), ("description", "C", "t")),
    "task": (("title", "B", "t"), ("description", "C", "t")),
    "comment": (("body", "B", "t"),),
    "person": (("display_name", "B", "t"),),
}
# trigram indexes over the folded text: the typo-tolerant and the short-text path
_TRIGRAMS: dict[str, tuple[str, ...]] = {
    "production": ("code", "title"),
    "organization": ("name",),
    "production_entity": ("code", "name"),
    "task": ("title",),
    "person": ("display_name",),
}


def _vector(columns: tuple[tuple[str, str, str], ...]) -> str:
    parts: list[str] = []
    for column, weight, kind in columns:
        configs = ("backlot.backlot_fold",) if kind == "c" else ("backlot.backlot_hu", "backlot.backlot_en", "backlot.backlot_fold")
        for config in configs:
            parts.append(f"setweight(to_tsvector('{config}'::regconfig, coalesce({column}, '')), '{weight}')")
    return " || ".join(parts)


def upgrade() -> None:
    op.execute("CREATE EXTENSION IF NOT EXISTS unaccent")
    op.execute("CREATE EXTENSION IF NOT EXISTS pg_trgm")
    schema = op.get_bind().exec_driver_sql(
        "SELECT n.nspname FROM pg_extension e JOIN pg_namespace n ON n.oid = e.extnamespace WHERE e.extname = 'unaccent'"
    ).scalar_one()
    unaccent = f'"{schema}".unaccent'
    # Hungarian keeps its accents for the stemmer (it cuts the suffixes by the accented endings: vízesésnél -> vízesés); English folds them;
    # the fold configuration indexes every word exactly, with accents removed, so that a query typed without accents still finds it.
    op.execute("CREATE TEXT SEARCH CONFIGURATION backlot.backlot_hu (COPY = pg_catalog.hungarian)")
    op.execute("CREATE TEXT SEARCH CONFIGURATION backlot.backlot_en (COPY = pg_catalog.english)")
    op.execute(f"ALTER TEXT SEARCH CONFIGURATION backlot.backlot_en ALTER MAPPING FOR hword, hword_part, word WITH {unaccent}, english_stem")
    op.execute("CREATE TEXT SEARCH CONFIGURATION backlot.backlot_fold (COPY = pg_catalog.simple)")
    op.execute(f"ALTER TEXT SEARCH CONFIGURATION backlot.backlot_fold ALTER MAPPING FOR hword, hword_part, word, asciiword, asciihword, hword_asciipart, numword, numhword, hword_numpart WITH {unaccent}, simple")
    # unaccent(regdictionary, text) is only STABLE, but the folding never changes for a given dictionary: the wrapper is what indexes need
    op.execute(
        f"""
        CREATE FUNCTION backlot.f_norm(value text) RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT AS $$
            SELECT lower({unaccent}('{unaccent}'::regdictionary, value))
        $$"""
    )
    for table, columns in _VECTORS.items():
        op.execute(f"ALTER TABLE backlot.{table} ADD COLUMN search_vector tsvector GENERATED ALWAYS AS ({_vector(columns)}) STORED")
        op.execute(f"CREATE INDEX {table}_search_idx ON backlot.{table} USING gin (search_vector)")
    for table, trigram_columns in _TRIGRAMS.items():
        for column in trigram_columns:
            op.execute(f"CREATE INDEX {table}_{column}_trgm_idx ON backlot.{table} USING gin (backlot.f_norm({column}) gin_trgm_ops)")
    op.execute(
        """
        CREATE TABLE backlot.saved_search (
            id            uuid PRIMARY KEY,
            person_id     uuid NOT NULL REFERENCES backlot.person(id),
            production_id uuid REFERENCES backlot.production(id) ON DELETE CASCADE,
            name          text NOT NULL CHECK (btrim(name) <> '' AND length(name) <= 200),
            query         jsonb NOT NULL CHECK (jsonb_typeof(query) = 'object' AND length(query::text) <= 20000),
            shared        boolean NOT NULL DEFAULT false CHECK (NOT shared OR production_id IS NOT NULL),
            created_at  timestamptz NOT NULL DEFAULT now(),
            updated_at  timestamptz NOT NULL DEFAULT now(),
            created_by  text        NOT NULL,
            updated_by  text        NOT NULL,
            row_version integer     NOT NULL DEFAULT 1 CHECK (row_version >= 1)
        )"""
    )
    op.execute("CREATE UNIQUE INDEX saved_search_name_idx ON backlot.saved_search (person_id, production_id, name) NULLS NOT DISTINCT")
    op.execute("CREATE INDEX saved_search_shared_idx ON backlot.saved_search (production_id) WHERE shared")


def downgrade() -> None:
    op.execute("DROP TABLE backlot.saved_search")
    for table, trigram_columns in _TRIGRAMS.items():
        for column in trigram_columns:
            op.execute(f"DROP INDEX backlot.{table}_{column}_trgm_idx")
    for table in _VECTORS:
        op.execute(f"DROP INDEX backlot.{table}_search_idx")
        op.execute(f"ALTER TABLE backlot.{table} DROP COLUMN search_vector")
    for statement in (
        "DROP FUNCTION backlot.f_norm(text)",
        "DROP TEXT SEARCH CONFIGURATION backlot.backlot_fold",
        "DROP TEXT SEARCH CONFIGURATION backlot.backlot_en",
        "DROP TEXT SEARCH CONFIGURATION backlot.backlot_hu",
    ):
        op.execute(statement)
    # the extensions stay: other objects of the database may use them (ltree is kept the same way in 0003)
