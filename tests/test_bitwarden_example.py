#!/usr/bin/env python3
import importlib.util
import json
import os
import shlex
import subprocess
import sys
import tempfile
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

    def test_bw_copy_script_two_step_with_stubs(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            bin_dir = base / "bin"
            bin_dir.mkdir()
            item_json = json.dumps({
                "id": "item-1",
                "name": "Mail",
                "login": {
                    "password": "fake-pw-999",
                    "username": "10908",
                    "uris": [{"uri": "https://mail.example.com"}],
                },
            })

            def write_exe(path, content):
                path.write_text(content, encoding="utf-8")
                path.chmod(0o755)

            write_exe(
                bin_dir / "bw",
                "#!/usr/bin/env bash\n"
                'if [ "${1:-}" = "status" ]; then\n'
                '    echo \'{"status":"unlocked"}\'\n'
                "    exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "list" ] && [ "${2:-}" = "items" ]; then\n'
                f"    printf '%s\\n' {shlex.quote(json.dumps([json.loads(item_json)]))}\n"
                "    exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "get" ] && [ "${2:-}" = "item" ] && [ "${3:-}" = "item-1" ]; then\n'
                f"    printf '%s\\n' {shlex.quote(item_json)}\n"
                "    exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "get" ] && [ "${2:-}" = "password" ] && [ "${3:-}" = "item-1" ]; then\n'
                "    echo 'fake-pw-999'\n"
                "    exit 0\n"
                "fi\n"
                "exit 1\n",
            )
            clip_path = base / "clip.txt"
            for tool in ("pbcopy", "xclip"):
                write_exe(bin_dir / tool, f"#!/usr/bin/env bash\ncat > {shlex.quote(str(clip_path))}\n")

            selector = base / "fake-yaziui"
            write_exe(
                selector,
                "#!/usr/bin/env bash\n"
                f'count_file={shlex.quote(str(base / "yaziui_calls"))}\n'
                'n=0\n'
                '[ -f "$count_file" ] && n=$(cat "$count_file")\n'
                'n=$((n + 1))\n'
                'printf "%s\\n" "$n" > "$count_file"\n'
                'if [ "$n" -eq 1 ]; then\n'
                f'    cat > {shlex.quote(str(base / "stdin1.json"))}\n'
                '    printf "item-1\\n"\n'
                'elif [ "$n" -eq 2 ]; then\n'
                f'    cat > {shlex.quote(str(base / "stdin2.json"))}\n'
                '    printf "password\\n"\n'
                "fi\n"
                "exit 0\n",
            )

            env = os.environ.copy()
            env["PATH"] = str(bin_dir) + os.pathsep + env.get("PATH", "")
            env["YAZIUI_BIN"] = str(selector)
            env["DISPLAY"] = ":0"
            env.pop("WAYLAND_DISPLAY", None)

            res = subprocess.run(
                ["bash", str(ROOT / "examples" / "bw-copy.sh")],
                env=env, text=True, capture_output=True, timeout=15,
            )
            self.assertEqual(res.returncode, 0, f"stdout={res.stdout!r} stderr={res.stderr!r}")

            stdin1 = (base / "stdin1.json").read_text(encoding="utf-8")
            self.assertTrue(stdin1.strip())
            self.assertIsInstance(json.loads(stdin1), list)

            menu = json.loads((base / "stdin2.json").read_text(encoding="utf-8"))
            self.assertIsInstance(menu, list)
            self.assertTrue(menu, f"field menu must not be empty, got: {menu!r}")
            self.assertIn("password", [entry.get("id") for entry in menu])
            self.assertEqual(clip_path.read_text(encoding="utf-8"), "fake-pw-999")

    def test_bw_copy_script_no_clipboard_tool_leaks_nothing_to_stdout(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            clean_bin = base / "clean_bin"
            clean_bin.mkdir()
            stub_bin = base / "stub_bin"
            stub_bin.mkdir()

            excluded = {"pbcopy", "xclip", "xsel", "wl-copy"}
            for sysdir in (Path("/usr/bin"), Path("/bin")):
                if not sysdir.is_dir():
                    continue
                for entry in sysdir.iterdir():
                    if entry.name in excluded:
                        continue
                    dst = clean_bin / entry.name
                    if dst.exists() or dst.is_symlink():
                        continue
                    try:
                        os.symlink(entry, dst)
                    except FileExistsError:
                        pass

            def write_exe(path, content):
                path.write_text(content, encoding="utf-8")
                path.chmod(0o755)

            item_json = json.dumps({
                "id": "item-1",
                "name": "Mail",
                "login": {
                    "password": "fake-pw-999",
                    "username": "10908",
                    "uris": [{"uri": "https://mail.example.com"}],
                },
            })
            write_exe(
                stub_bin / "bw",
                "#!/usr/bin/env bash\n"
                'if [ "${1:-}" = "status" ]; then\n'
                '    echo \'{"status":"unlocked"}\'\n'
                "    exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "list" ] && [ "${2:-}" = "items" ]; then\n'
                f"    printf '%s\\n' {shlex.quote(json.dumps([json.loads(item_json)]))}\n"
                "    exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "get" ] && [ "${2:-}" = "item" ] && [ "${3:-}" = "item-1" ]; then\n'
                f"    printf '%s\\n' {shlex.quote(item_json)}\n"
                "    exit 0\n"
                "fi\n"
                'if [ "${1:-}" = "get" ] && [ "${2:-}" = "password" ] && [ "${3:-}" = "item-1" ]; then\n'
                "    echo 'fake-pw-999'\n"
                "    exit 0\n"
                "fi\n"
                "exit 1\n",
            )
            selector = base / "fake-yaziui"
            write_exe(
                selector,
                "#!/usr/bin/env bash\n"
                f'count_file={shlex.quote(str(base / "yaziui_calls"))}\n'
                'n=0\n'
                '[ -f "$count_file" ] && n=$(cat "$count_file")\n'
                'n=$((n + 1))\n'
                'printf "%s\\n" "$n" > "$count_file"\n'
                'if [ "$n" -eq 1 ]; then\n'
                '    cat >/dev/null\n'
                '    printf "item-1\\n"\n'
                'elif [ "$n" -eq 2 ]; then\n'
                '    cat >/dev/null\n'
                '    printf "password\\n"\n'
                "fi\n"
                "exit 0\n",
            )

            env = os.environ.copy()
            env["PATH"] = str(stub_bin) + os.pathsep + str(clean_bin)
            env["YAZIUI_BIN"] = str(selector)
            env.pop("WAYLAND_DISPLAY", None)
            env.pop("DISPLAY", None)

            res = subprocess.run(
                ["bash", str(ROOT / "examples" / "bw-copy.sh")],
                env=env, text=True, capture_output=True, timeout=15,
            )
            self.assertNotEqual(res.returncode, 0)
            self.assertEqual(res.stdout, "")
            self.assertNotIn("fake-pw-999", res.stderr)
            self.assertNotIn("fake-pw-999", res.stdout)


if __name__ == "__main__":
    unittest.main()
