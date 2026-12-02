"""Aoi (qwen.py): không chạy được lệnh xóa/dọn, không chạy công cụ không được cấp."""
import unittest
from unittest import mock

from izumi import qwen
from izumi.commands import Command, CommandError


class FakeCatalog:
    def __init__(self):
        self.called = []

    def get(self, name):
        short = name.split(".", 1)[1]
        return Command(name=name, service="s", description="", input_schema={}, source="openapi",
                       destructive=short == "item")

    def call(self, name, args):
        self.called.append(name)
        return {"ok": True}


class QwenGuardTest(unittest.TestCase):
    def test_destructive_blocked(self):
        cat = FakeCatalog()
        for name in ("s.item", "s.delete_asset", "s.system_gc", "s.remove_character"):
            for tool, args in (("hub_call_command", {"name": name}), (name, {})):
                with self.assertRaises(CommandError):
                    qwen._exec_tool(tool, args, None, None, cat)
        self.assertEqual(cat.called, [])
        qwen._exec_tool("hub_call_command", {"name": "s.health"}, None, None, cat)
        self.assertEqual(cat.called, ["s.health"])

    def test_tool_not_granted(self):
        replies = [{"message": {"tool_calls": [{"function": {"name": "hub_stop_service", "arguments": {}}}]}},
                   {"message": {"content": "xong"}}]
        with mock.patch.object(qwen, "_http_json", side_effect=replies), mock.patch.object(qwen, "_exec_tool") as run:
            out = qwen.chat([{"role": "user", "content": "x"}], reg=None, sup=None, cat=None, allow_tools=False)
        run.assert_not_called()
        self.assertFalse(out["tool_calls"][0]["ok"])


if __name__ == "__main__":
    unittest.main()
