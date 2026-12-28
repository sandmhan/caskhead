#!/usr/bin/env python3
"""Exercise the browser's local HTTP contract without a browser/driver download."""

import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import stat
import struct
import subprocess
import sys
from urllib.parse import urlencode
import zlib


ORIGIN = "http://127.0.0.1:8080"
COLLECTION = "/owner/collection"
ORIGINAL = "/owner/ui/legacy/1"
PROJECTION = "/owner/ui/collection/1"
LOGIN = "/owner/login"
FORM = "application/x-www-form-urlencoded"
NAME = "Synthetic Gift Rye"
OTHER = "Synthetic Decoy Malt"
LOCATION = "Gift shelf"
EDITED = "Gift cabinet"
PNG_MAGIC = b"\x89PNG\r\n\x1a\n"


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def request(path, expected, *, body=None, cookie=None, mime=FORM, origin=ORIGIN,
            headers=None):
    method = "GET" if body is None else "POST"
    fields = dict(headers or {})
    if cookie:
        fields["Cookie"] = cookie
    if body is not None:
        fields.update(Origin=origin, **{"Content-Type": mime})
    client = http.client.HTTPConnection("127.0.0.1", 8080, timeout=10)
    try:
        client.request(method, path, body, fields)
        response = client.getresponse()
        require(response.status == expected,
                f"{method} {path}: expected HTTP {expected}, got {response.status}")
        if path.startswith("/owner") and expected != 404:
            for name, value in (("Cache-Control", "no-store"),
                                ("Referrer-Policy", "no-referrer"),
                                ("X-Content-Type-Options", "nosniff"),
                                ("Content-Security-Policy", "frame-ancestors 'none'")):
                require(value in (response.headers.get(name) or ""),
                        f"{method} {path}: missing {name} protection")
        return response.headers, response.read()
    finally:
        client.close()


def redirect(headers):
    require(headers.get("Location") == COLLECTION, "expected a same-origin collection redirect")


def write_json(path, cookie, data, expected=303, **kwargs):
    headers, _ = request(path, expected, body=json.dumps(data), cookie=cookie,
                         mime="application/json", **kwargs)
    if expected == 303:
        redirect(headers)


def hidden(page, field):
    match = re.search(rb'name="' + field + rb'" value="([0-9a-f]{64})"', page)
    require(match, "owner page lacks expected hidden form field")
    return match[1].decode("ascii")


def sign_in(data):
    _, page = request(LOGIN, 200)
    require(b'<form action="/owner/login"' in page and b'type="password"' in page,
            "missing owner sign-in form")
    request(LOGIN, 400, headers={"Host": "untrusted.invalid"})
    request(COLLECTION, 401)
    for path in ("/owner/pair.js", "/mobile"):
        request(path, 404)
    for path in ("/owner/form.js", "/owner/collection.css"):
        _, asset = request(path, 200)
        require(asset, "sign-in asset is empty")
    codes = list(data.glob("owner-8080-*.txt"))
    require(codes, "no owner sign-in file under the data bind")
    code = max(codes, key=lambda p: p.lstat().st_mtime_ns)
    info = code.lstat()
    require(stat.S_ISREG(info.st_mode) and stat.S_IMODE(info.st_mode) == 0o600
            and info.st_uid == os.getuid(), "owner sign-in file is not private to the caller")
    token = code.read_text(encoding="ascii").strip()
    require(re.fullmatch(r"[0-9a-f]{64}", token), "invalid owner sign-in file format")
    require(token.encode() not in page, "sign-in page exposes the launch code")
    body = urlencode({"token": token})
    request(LOGIN, 403, body=body, origin="http://untrusted.invalid")
    request(LOGIN, 401, body=urlencode({"token": "0" * 64}))
    headers, _ = request(LOGIN, 303, body=body)
    redirect(headers)
    cookie = headers.get("Set-Cookie", "")
    attrs = {value.strip().lower() for value in cookie.split(";")[1:]}
    require({"httponly", "samesite=strict", "path=/owner"} <= attrs
            and not any(value.startswith("domain=") for value in attrs),
            "insecure owner session cookie attributes")
    require(not code.exists(), "redeemed launch file was not removed")
    request(LOGIN, 401, body=body)
    return cookie.split(";", 1)[0], token


def collection(cookie, path):
    return request(path, 200, cookie=cookie)[1]


def assert_renderer(work, cookie, page, redesign):
    manifest = json.loads((work / "frontend/owner/manifest.json").read_text(encoding="utf-8"))
    for asset in manifest:
        path = asset["path"]
        require((path.encode() in page) == redesign, "unexpected owner renderer")
        request(path, 401 if redesign else 404)
        if redesign:
            headers, body = request(path, 200, cookie=cookie)
            require(headers.get("Content-Type", "").split(";")[0] == asset["mime"]
                    and len(body) == asset["bytes"]
                    and hashlib.sha256(body).hexdigest() == asset["sha256"],
                    "served redesign assets differ from the locked manifest")
        else:
            request(path, 404, cookie=cookie)
    if redesign:
        request(PROJECTION, 401)
        request(PROJECTION, 403, cookie=cookie, headers={"X-Caskhead-Csrf": "0" * 64})
    else:
        request(PROJECTION, 404, cookie=cookie)
        require(b'href="/owner/new">Add bottle</a>' in page,
                "original collection has no add action")


def assert_projection(cookie, csrf, expected):
    headers, body = request(PROJECTION, 200, cookie=cookie, headers={"X-Caskhead-Csrf": csrf})
    require(headers.get("Content-Type", "").split(";")[0] == "application/json",
            "redesign collection did not return JSON")
    items = json.loads(body)["items"]
    require([(i["name"], i["bottle"], i["revision"], i["location"], i["has_photo"])
             for i in items] == expected, "redesign collection differs from saved purchases")


def create(cookie, name, path):
    _, form = request("/owner/new", 200, cookie=cookie)
    require(b'action="/owner/new"' in form, "missing add-bottle form")
    if name == NAME:
        _, asset = request("/owner/new.js", 200, cookie=cookie)
        require(asset, "add-bottle asset is empty")
    draft = hidden(form, b"draft")
    fields = dict(csrf=hidden(form, b"csrf"), draft=draft, confirm=True,
                  name=name, brand="Fixture", capacity_ml=700, location=LOCATION)
    if name == NAME:
        write_json("/owner/new", None, fields, 401)
        write_json("/owner/new", cookie, fields, 403, origin="http://untrusted.invalid")
        write_json("/owner/new", cookie, dict(fields, csrf="0" * 64), 403)
        require(b"No bottles on this page." in collection(cookie, path),
                "a rejected write appeared in the collection")
    write_json("/owner/new", cookie, fields)
    return draft[32:]


def search(cookie, csrf, path):
    write_json("/owner/filters", cookie, dict(csrf=csrf, search="Gift Rye", kind="",
               location="", tag="", status="", sort="name", archived=False))
    page = collection(cookie, path)
    require(f"<h2>{NAME}</h2>".encode() in page and f"<h2>{OTHER}</h2>".encode() not in page,
            "search did not isolate the gift purchase")
    return page


def assert_purchase(page, bottle, revision, location):
    match = f'data-purchase="{bottle}" data-revision="{revision}"'.encode()
    require(match in page and f">Location: {location}</p>".encode() in page,
            "collection is missing the expected purchase revision or location")


def png_fixture():
    def chunk(tag, value):
        return (struct.pack("!I", len(value)) + tag + value
                + struct.pack("!I", zlib.crc32(tag + value)))

    return (PNG_MAGIC + chunk(b"IHDR", struct.pack("!IIBBBBB", 1, 1, 8, 2, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(b"\x00\x20\x80\xc0")) + chunk(b"IEND", b""))


def photo_headers(csrf, bottle):
    return {"X-Caskhead-Csrf": csrf, "X-Caskhead-Bottle": bottle}


def read_photo(cookie, csrf, bottle):
    headers, png = request("/owner/photo", 200, cookie=cookie,
                           headers=photo_headers(csrf, bottle))
    require(headers.get("Content-Type") == "image/png" and png.startswith(PNG_MAGIC)
            and headers.get("X-Caskhead-Revision") == "3", "unexpected saved photo response")
    return png


def check_tasting(cookie, csrf, bottle):
    headers = photo_headers(csrf, bottle)
    headers["X-Caskhead-Revision"] = "3"
    _, body = request("/owner/tastings", 200, cookie=cookie, headers=headers)
    notes = json.loads(body)["notes"]
    require(len(notes) == 1 and notes[0]["notes"] == "Orange peel"
            and notes[0]["rating"] == "8.5", "missing saved tasting")


def catalog(cookie, csrf, expected):
    _, body = request('/owner/ui/catalog', expected, cookie=cookie,
                      headers={'X-Caskhead-Csrf': csrf}, mime='application/json',
                      body=json.dumps({'q': '00000000000116', 'page': 1}))
    if expected == 200:
        page = json.loads(body)
        require(page['total'] == 1 and page['entries'][0]['id'] == 'example:amber-7',
                'Read-only catalog lookup failed')


def populate(work, cookie, csrf):
    catalog(cookie, csrf, 200)
    assert_projection(cookie, csrf, [])
    require(b"No bottles on this page." in collection(cookie, ORIGINAL),
            "synthetic collection is not empty")
    bottle = create(cookie, NAME, ORIGINAL)
    create(cookie, OTHER, ORIGINAL)
    require(f"<h2>{OTHER}</h2>".encode() in collection(cookie, ORIGINAL), "decoy purchase is missing")
    assert_purchase(search(cookie, csrf, ORIGINAL), bottle, "1", LOCATION)
    write_json("/owner/acquisition", cookie, dict(csrf=csrf, confirm=True, bottle=bottle,
               revision="1", purchase_date="", cost_minor="", currency="", location=EDITED))
    assert_purchase(search(cookie, csrf, ORIGINAL), bottle, "2", EDITED)
    target = dict(photo_headers(csrf, bottle), **{"X-Caskhead-Revision": "2"})
    headers, _ = request("/owner/photo", 303, body=png_fixture(), cookie=cookie,
                         mime="image/png", headers=target)
    redirect(headers)
    (work / "expected.png").write_bytes(read_photo(cookie, csrf, bottle))
    draft = re.search(rb'data-tasting="' + bottle.encode() +
                      rb'" data-revision="3" data-draft="([0-9a-f]{32})"', collection(cookie, ORIGINAL))
    require(draft, "missing tasting draft")
    write_json("/owner/tastings", cookie, dict(csrf=csrf, confirm=True, bottle=bottle,
               draft=draft[1].decode(), revision="3", date="2025-01-01", tags=[],
               rating="8.5", notes="Orange peel"))
    check_tasting(cookie, csrf, bottle)
    assert_projection(cookie, csrf, [(NAME, bottle, "3", EDITED, True)])
    (work / "bottle").write_text(bottle, encoding="ascii")


def reopen(work, cookie, csrf, redesign):
    if redesign:
        catalog(cookie, csrf, 503)  # The restore must not bundle a reference file.
    path = ORIGINAL if redesign else COLLECTION
    page = collection(cookie, path)
    require(f"<h2>{OTHER}</h2>".encode() in page, "fresh session lacks the unfiltered collection")
    bottle = (work / "bottle").read_text(encoding="ascii")
    assert_purchase(search(cookie, csrf, path), bottle, "3", EDITED)
    if redesign:
        assert_projection(cookie, csrf, [(NAME, bottle, "3", EDITED, True)])
    check_tasting(cookie, csrf, bottle)
    require(read_photo(cookie, csrf, bottle) == (work / "expected.png").read_bytes(),
            "photo changed after reopening")


def download(work, cookie, csrf):
    payload = urlencode({"csrf": csrf, "confirm": "full"})
    request("/owner/backup.zip", 401, body=payload)
    headers, archive = request("/owner/backup.zip", 200, body=payload, cookie=cookie)
    require(headers.get("Content-Type") == "application/zip"
            and headers.get("Content-Disposition") == 'attachment; filename="caskhead.zip"'
            and archive.startswith(b"PK\x03\x04"), "backup did not return a ZIP attachment")
    (work / "recovery" / "owner.zip").write_bytes(archive)


def main(phase, work, engine, container):
    os.umask(0o077)
    old_cookie = None
    if phase != "populate":
        old_cookie = (work / "previous-cookie").read_text(encoding="ascii")
        request(COLLECTION, 401, cookie=old_cookie)
    cookie, token = sign_in(work / "data")
    if old_cookie:
        request(COLLECTION, 401, cookie=old_cookie)
    redesign = phase != "recreated"
    page = collection(cookie, COLLECTION)
    assert_renderer(work, cookie, page, redesign)
    csrf = hidden(page, b"csrf")
    if phase == "populate":
        populate(work, cookie, csrf)
    else:
        reopen(work, cookie, csrf, redesign)
        if phase == "recreated":
            download(work, cookie, csrf)
    (work / "previous-cookie").write_text(cookie, encoding="ascii")
    cli = [engine, "--remote=false"] if engine == "podman" else [engine]
    logs = subprocess.run([*cli, "logs", container], capture_output=True, check=False)
    require(logs.returncode == 0, "could not inspect container logs")
    require(not any(secret.encode() in logs.stdout + logs.stderr
                    for secret in (token, cookie.split("=", 1)[1], csrf)),
            "container logs expose an owner credential")
    print(f"Owner HTTP {phase} ({'default redesign' if redesign else 'explicit legacy'}) passed")


if __name__ == "__main__":
    try:
        phase, work, engine, container = sys.argv[1:]
        require(phase in {"populate", "recreated", "restored"}, "unknown test phase")
        main(phase, Path(work), engine, container)
    except RuntimeError as error:
        sys.exit(str(error))
    except (OSError, ValueError, http.client.HTTPException) as error:
        # Never dump a response, credential-bearing argument, or local path.
        sys.exit(f"Container owner HTTP check could not complete ({type(error).__name__})")
