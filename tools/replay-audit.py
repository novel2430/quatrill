#!/usr/bin/env python3
"""Read-only local Replay storage audit. No song titles, paths or raw inputs in output."""
import argparse
import json
import os
import sqlite3
from pathlib import Path


def main():
    data = Path(os.environ.get('XDG_DATA_HOME', ''))
    if not data.is_absolute():
        data = Path.home() / '.local/share'
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--db', type=Path, default=data / 'quatrill/scores.db')
    args = parser.parse_args()
    db = args.db.resolve(strict=True)
    with sqlite3.connect(db.as_uri() + '?mode=ro', uri=True) as conn:
        conn.execute('PRAGMA query_only=ON')
        conn.execute('BEGIN')
        version = conn.execute('PRAGMA user_version').fetchone()[0]
        if version != 2:
            parser.error(f'Expected schema v2, got {version}')
        totals = conn.execute('''SELECT count(*), count(replay_tsv),
            coalesce(sum(length(CAST(replay_tsv AS BLOB))),0),
            coalesce(sum(length(CAST(inputs_tsv AS BLOB))),0),
            coalesce(sum(length(CAST(clears_tsv AS BLOB))),0),
            coalesce(sum(length(CAST(judgments_tsv AS BLOB))),0),
            coalesce(max(length(CAST(replay_tsv AS BLOB))),0)
            FROM scores''').fetchone()
        recent = conn.execute('''SELECT id,rate,offset_ms,late_edges,
            length(CAST(replay_tsv AS BLOB)),length(CAST(inputs_tsv AS BLOB)),
            length(CAST(judgments_tsv AS BLOB)) FROM scores ORDER BY id DESC LIMIT 20''').fetchall()
        pages = conn.execute('PRAGMA page_count').fetchone()[0]
        page_size = conn.execute('PRAGMA page_size').fetchone()[0]
    result = dict(schema=version, attempts=totals[0], journal_attempts=totals[1],
                  legacy_attempts=totals[0]-totals[1], journal_bytes=totals[2],
                  input_bytes=totals[3], clear_bytes=totals[4], judgment_bytes=totals[5],
                  max_journal_bytes=totals[6], logical_db_bytes=pages*page_size,
                  recent=[dict(zip(('id','rate','offset_ms','late_edges','journal_bytes','input_bytes','judgment_bytes'), r)) for r in recent])
    print(json.dumps(result, indent=2))


if __name__ == '__main__':
    main()
