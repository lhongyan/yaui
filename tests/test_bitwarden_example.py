#!/usr/bin/env python3
import importlib.util
import json
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SPEC = importlib.util.spec_from_file_location("bitwarden_example", ROOT / "examples" / "bitwarden.py")
bw_ex = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bw_ex)


class BitwardenExampleTest(unittest.TestCase):
    def sample_item(self):
        return {
            "id": "item-1",
            "name": "Hand-China eip 汉得邮箱 10908",
            "folderId": None,
            "login": {
                "username": "10908",
                "password": "plain-pw",
                "uris": [{"uri": "https://mail.example.com"}],
            },
            "totp": "JBSWY3DPEHPK3PXP",
            "notes": "hongyan.li@hand-china.com",
            "fields": [
                {"name": "submit", "value": "登录", "type": 0},
                {"name": "旧密码 & SVN密码 & GIT密码", "value": "svn-pw", "type": 1},
            ],
        }

    def test_mapping_card_sections_and_secrets(self):
        tree = bw_ex.items_to_tree([self.sample_item()], [])
        self.assertEqual(len(tree), 1)
        self.assertEqual(tree[0]["name"], "无文件夹")
        leaf = tree[0]["children"][0]
        self.assertEqual(leaf["id"], "item-1")
        sections = leaf["preview"]["sections"]
        titles = [s["title"] for s in sections]
        self.assertEqual(titles, ["登录凭据", "备注", "自定义字段"])
        pw = next(f for f in sections[0]["fields"] if f["label"] == "密码")
        self.assertEqual(pw["value"], "plain-pw")
        self.assertTrue(pw["secret"])
        hidden = sections[2]["fields"][1]
        self.assertTrue(hidden["secret"])
        self.assertEqual(hidden["value"], "svn-pw")
        # JSON serializable with Chinese preserved
        s = json.dumps(tree, ensure_ascii=False)
        self.assertIn("汉得邮箱", s)

    def test_cli_from_stdin_outputs_valid_tree(self):
        payload = json.dumps({"items": [self.sample_item()], "folders": []})
        res = subprocess.run(
            [sys.executable, str(ROOT / "examples" / "bitwarden.py"), "--from-stdin"],
            input=payload, text=True, capture_output=True, check=True,
        )
        tree = json.loads(res.stdout)
        self.assertEqual(tree[0]["children"][0]["name"], "Hand-China eip 汉得邮箱 10908")


if __name__ == "__main__":
    unittest.main()
