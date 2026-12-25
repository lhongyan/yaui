#!/usr/bin/env python3
"""Convert a Bitwarden vault (`bw list items` + folders) into a yaziui tree JSON."""
import json
import subprocess
import sys

NO_FOLDER = "无文件夹"


def _str_val(v):
    if v is None:
        return ""
    if isinstance(v, bool):
        return "true" if v else "false"
    return str(v)


def build_item_sections(item):
    sections = []
    login = item.get("login") or {}
    cred_fields = []
    username = _str_val(login.get("username"))
    password = _str_val(login.get("password"))
    if username:
        cred_fields.append({"label": "用户名", "value": username})
    if password:
        cred_fields.append({"label": "密码", "value": password, "secret": True})
    for u in login.get("uris") or []:
        uri = _str_val((u or {}).get("uri")) if isinstance(u, dict) else ""
        if uri:
            cred_fields.append({"label": "网址", "value": uri})
    if item.get("totp"):
        cred_fields.append({"label": "TOTP", "value": "已配置验证器密钥（可用外层脚本 bw get totp 获取）"})
    if cred_fields:
        sections.append({"title": "登录凭据", "fields": cred_fields})

    notes = _str_val(item.get("notes"))
    if notes:
        sections.append({"title": "备注", "fields": [{"label": "内容", "value": notes}]})

    custom_fields = []
    for f in item.get("fields") or []:
        if not isinstance(f, dict):
            continue
        label = _str_val(f.get("name"))
        value = _str_val(f.get("value"))
        if not label and not value:
            continue
        entry = {"label": label or "字段", "value": value}
        if f.get("type") == 1:
            entry["secret"] = True
        custom_fields.append(entry)
    if custom_fields:
        sections.append({"title": "自定义字段", "fields": custom_fields})

    return sections


def items_to_tree(items, folders):
    folder_names = {}
    for f in folders or []:
        if isinstance(f, dict) and f.get("id"):
            folder_names[f["id"]] = _str_val(f.get("name")) or NO_FOLDER

    groups = {}
    for item in items or []:
        fid = item.get("folderId")
        fname = folder_names.get(fid, NO_FOLDER) if fid else NO_FOLDER
        groups.setdefault(fname, []).append(item)

    tree = []
    for fname in sorted(groups.keys()):
        nodes = []
        for item in sorted(groups[fname], key=lambda it: _str_val(it.get("name"))):
            name = _str_val(item.get("name")) or "(未命名)"
            sections = build_item_sections(item)
            preview = {"sections": sections} if sections else {"text": "（无可预览字段）"}
            nodes.append({"id": item.get("id") or name, "name": name, "preview": preview})
        tree.append({"id": "folder:" + fname, "name": fname, "children": nodes})
    return tree


def _run_bw_json(args):
    res = subprocess.run(["bw"] + args, capture_output=True, text=True)
    if res.returncode != 0:
        raise RuntimeError(f"bw {' '.join(args)} 失败: {res.stderr.strip()}")
    return json.loads(res.stdout)


def main():
    if "--from-stdin" in sys.argv[1:]:
        payload = json.load(sys.stdin)
        items = payload.get("items", [])
        folders = payload.get("folders", [])
    else:
        items = _run_bw_json(["list", "items"])
        try:
            folders = _run_bw_json(["list", "folders"])
        except Exception:
            folders = []
    tree = items_to_tree(items, folders)
    sys.stdout.write(json.dumps(tree, ensure_ascii=False))


if __name__ == "__main__":
    main()
