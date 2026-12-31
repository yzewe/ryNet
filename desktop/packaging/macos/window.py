import os
import plistlib
import struct
import sys

ROOT = os.path.abspath(sys.argv[1])
WIDTH, HEIGHT, TITLE = 660, 400, 28
PLACES = {"ryNet.app": (180, 184), "Applications": (480, 184)}
PICTURE = ".background/background.tiff"
EPOCH = 2082844800


def tag(n, data):
    return struct.pack(">hh", n, len(data)) + data + b"\0" * (len(data) % 2)


def text(s):
    return struct.pack(">h", len(s)) + s.encode("utf-16-be")


def alias(path):
    volume, (folder, name) = os.path.basename(ROOT), os.path.split(path)
    at = [os.stat(p) for p in (ROOT, os.path.join(ROOT, folder), os.path.join(ROOT, path))]
    born = [int(getattr(s, "st_birthtime", s.st_ctime)) + EPOCH for s in at]
    body = struct.pack(
        ">h28pI2shI64pII4s4shhI2s10s",
        0, volume.encode(), born[0], b"H+", 0, at[1].st_ino, name.encode(), at[2].st_ino, born[2], b"\0" * 4, b"\0" * 4, -1, -1, 0, b"\0\0", b"",
    )
    body += tag(0, folder.encode())
    body += tag(16, struct.pack(">Q", born[0] << 16)) + tag(17, struct.pack(">Q", born[2] << 16))
    body += tag(1, struct.pack(">I", at[1].st_ino))
    body += tag(2, f"{volume}:{folder}:\0{name}".encode())
    body += tag(14, text(name)) + tag(15, text(volume))
    body += tag(18, f"/{path}".encode()) + tag(19, f"/Volumes/{volume}".encode())
    body += struct.pack(">hh", -1, 0)
    return struct.pack(">4shh", b"\0" * 4, 8 + len(body), 2) + body


def record(name, code, kind, value):
    head = struct.pack(">I", len(name)) + name.encode("utf-16-be") + code + kind
    return head + (struct.pack(">I", len(value)) + value if kind == b"blob" else value)


def plist(d):
    return plistlib.dumps(d, fmt=plistlib.FMT_BINARY)


def store():
    frame = {
        "ContainerShowSidebar": False, "ShowPathbar": False, "ShowSidebar": False, "ShowStatusBar": False, "ShowTabView": False, "ShowToolbar": False,
        "PreviewPaneVisibility": False, "SidebarWidth": 0, "WindowBounds": "{{200, 240}, {%d, %d}}" % (WIDTH, HEIGHT + TITLE),
    }
    icons = {
        "viewOptionsVersion": 1, "arrangeBy": "none", "iconSize": 128.0, "textSize": 13.0, "gridSpacing": 100.0, "gridOffsetX": 0.0, "gridOffsetY": 0.0,
        "labelOnBottom": True, "showIconPreview": True, "showItemInfo": False, "scrollPositionX": 0.0, "scrollPositionY": 0.0,
        "backgroundType": 2, "backgroundImageAlias": alias(PICTURE),
        "backgroundColorRed": 1.0, "backgroundColorGreen": 1.0, "backgroundColorBlue": 1.0,
    }
    records = [
        record(".", b"bwsp", b"blob", plist(frame)),
        record(".", b"icvp", b"blob", plist(icons)),
        record(".", b"vSrn", b"long", struct.pack(">I", 1)),
    ]
    for name, (x, y) in sorted(PLACES.items(), key=lambda p: p[0].lower()):
        records.append(record(name, b"Iloc", b"blob", struct.pack(">IIHHHH", x, y, 0xFFFF, 0xFFFF, 0xFFFF, 0)))
    leaf = struct.pack(">II", 0, len(records)) + b"".join(records)
    assert len(leaf) <= 4096
    table = struct.pack(">II", 3, 0) + struct.pack(">256I", 2048 | 11, 32 | 5, 4096 | 12, *[0] * 253)
    table += struct.pack(">I", 1) + b"\x04DSDB" + struct.pack(">I", 1)
    for n in range(32):
        free = [1 << n] if 6 <= n <= 10 or 13 <= n <= 30 else []
        table += struct.pack(">I", len(free)) + b"".join(struct.pack(">I", x) for x in free)
    head = struct.pack(">4sIII", b"Bud1", 2048, 2048, 2048) + b"\0" * 16
    tree = struct.pack(">IIIII", 2, 0, len(records), 1, 4096)
    out = bytearray(8192)
    for at, data in ((0, head), (32, tree), (2048, table), (4096, leaf)):
        out[at:at + len(data)] = data
    return struct.pack(">I", 1) + bytes(out)


with open(os.path.join(ROOT, ".DS_Store"), "wb") as f:
    f.write(store())
