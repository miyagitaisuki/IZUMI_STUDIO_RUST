import shutil
import subprocess
import unittest

from izumi import doctor, repos
from izumi.registry import Registry
from tests.helpers import config, free_port, http_service, make_workspace


class DoctorReposTest(unittest.TestCase):
    def setUp(self):
        self.tmp, self.root = make_workspace()
        self.reg = Registry(config(self.root, fake=http_service(free_port())))

    def tearDown(self):
        self.tmp.cleanup()

    def test_doctor_reports_and_hides_secrets(self):
        import os

        os.environ["ANTHROPIC_API_KEY"] = "sk-bi-mat"
        try:
            checks = doctor.run(self.reg, check_modules=False)
        finally:
            del os.environ["ANTHROPIC_API_KEY"]
        by = {(c.group, c.name): c for c in checks}
        self.assertEqual(by[("services", "fake")].level, "ok")
        self.assertEqual(by[("env", "ANTHROPIC_API_KEY")].detail, "đã đặt")
        self.assertNotIn("sk-bi-mat", repr(checks))
        self.assertEqual(sum(doctor.summary(checks).values()), len(checks))

    def test_doctor_flags_missing_entry_file(self):
        (self.root / "FakeRepo" / "server.py").unlink()
        checks = {c.name: c for c in doctor.run(self.reg, check_modules=False) if c.group == "services"}
        self.assertEqual(checks["fake"].level, "fail")
        self.assertIn("server.py", checks["fake"].detail)

    @unittest.skipUnless(shutil.which("git"), "cần git")
    def test_repos_status(self):
        path = self.root / "FakeRepo"
        git = ["git", "-C", str(path), "-c", "user.name=t", "-c", "user.email=t@example.com"]
        subprocess.run([*git, "init", "-q", "-b", "main"], check=True)
        subprocess.run([*git, "add", "server.py"], check=True)
        subprocess.run([*git, "commit", "-qm", "đầu tiên"], check=True)
        rows = {r["key"]: r for r in repos.status_all(self.reg)}
        fake = rows["fake"]
        self.assertEqual(fake["branch"], "main")
        self.assertEqual(fake["state"], "dirty")  # mcp.py chưa commit
        self.assertEqual(fake["changed"], 1)
        self.assertEqual(fake["last_commit"]["subject"], "đầu tiên")
        self.assertFalse(fake["upstream"])


if __name__ == "__main__":
    unittest.main()
