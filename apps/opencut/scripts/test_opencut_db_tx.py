"""Unit tests cho Pha 4A: opencut_db.connect() busy_timeout=30000 và write_tx() BEGIN IMMEDIATE."""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import opencut_db  # noqa: E402


class OpenCutDbTxTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.db_path = Path(self.tmp.name) / "test_opencut.db"

    def tearDown(self):
        self.tmp.cleanup()

    def test_connect_sets_wal_and_busy_timeout_30000(self):
        conn = opencut_db.connect(self.db_path)
        try:
            mode = conn.execute("PRAGMA journal_mode;").fetchone()[0]
            busy = conn.execute("PRAGMA busy_timeout;").fetchone()[0]
            self.assertEqual(str(mode).lower(), "wal")
            self.assertEqual(int(busy), 30000)
        finally:
            conn.close()

    def test_write_tx_commits_and_rolls_back_atomically(self):
        conn = opencut_db.connect(self.db_path)
        try:
            with opencut_db.write_tx(conn):
                conn.execute("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT)")
                conn.execute("INSERT INTO items (id, name) VALUES (1, 'ok')")
            rows = conn.execute("SELECT id, name FROM items").fetchall()
            self.assertEqual(len(rows), 1)
            self.assertEqual(rows[0]["name"], "ok")

            with self.assertRaises(RuntimeError):
                with opencut_db.write_tx(conn):
                    conn.execute("INSERT INTO items (id, name) VALUES (2, 'rolled_back')")
                    raise RuntimeError("boom")
            rows_after = conn.execute("SELECT id, name FROM items").fetchall()
            self.assertEqual(len(rows_after), 1)
        finally:
            conn.close()


    def test_write_tx_rejects_nested_transaction_without_committing_outer(self):
        import sqlite3
        conn = opencut_db.connect(self.db_path)
        try:
            with opencut_db.write_tx(conn):
                conn.execute("CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT)")
            conn.execute("BEGIN")
            conn.execute("INSERT INTO items (id, name) VALUES (99, 'outer_uncommitted')")
            with self.assertRaises(sqlite3.OperationalError):
                with opencut_db.write_tx(conn):
                    pass
            conn.rollback()
            rows = conn.execute("SELECT id FROM items").fetchall()
            self.assertEqual(rows, [])
        finally:
            conn.close()


if __name__ == "__main__":
    unittest.main()
