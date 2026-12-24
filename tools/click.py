#!/usr/bin/env python3
"""Clicks at X Y, or drags from there to X2 Y2, in the Wayland session of WAYLAND_DISPLAY, through a virtual pointer. Used by shots.sh."""
# X Y WIDTH HEIGHT [X2 Y2]
import os, socket, struct, sys, time

x, y, width, height = map(int, sys.argv[1:5])
wire = socket.socket(socket.AF_UNIX)
wire.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))


def send(thing, request, *numbers, raw=b""):
    body = raw + struct.pack(f"={len(numbers)}I", *numbers)
    wire.sendall(struct.pack("=II", thing, (len(body) + 8) << 16 | request) + body)


send(1, 1, 2)  # wl_display.get_registry -> 2
send(1, 0, 3)  # wl_display.sync -> 3
data, manager = b"", None
done = False
while not done:
    data += wire.recv(65536)
    while len(data) >= 8:
        thing, head = struct.unpack("=II", data[:8])
        if len(data) < head >> 16:
            break
        body, data = data[8:head >> 16], data[head >> 16:]
        if thing == 2 and head & 0xFFFF == 0:
            name, length = struct.unpack("=II", body[:8])
            if body[8:8 + length - 1] == b"zwlr_virtual_pointer_manager_v1":
                manager = name
        done |= thing == 3
if manager is None:
    sys.exit("this compositor has no virtual pointer")
text = b"zwlr_virtual_pointer_manager_v1\0"
send(2, 0, raw=struct.pack("=II", manager, len(text)) + text.ljust(-(-len(text) // 4) * 4, b"\0") + struct.pack("=II", 1, 4))
send(4, 0, 0, 5)  # create_virtual_pointer, any seat -> 5
time.sleep(0.3)  # The app has to notice that there is a mouse.
now = lambda: int(time.monotonic() * 1000) & 0xFFFFFFFF
steps = [(1, x, y, width, height), (2, 0x110, 1), (2, 0x110, 0)]
if len(sys.argv) > 5:
    x2, y2 = map(int, sys.argv[5:7])
    steps[2:2] = [(1, x + (x2 - x) * i // 12, y + (y2 - y) * i // 12, width, height) for i in range(1, 13)] + [(1, x2, y2, width, height)] * 5
for step in steps:
    send(5, step[0], now(), *step[1:])
    send(5, 4)  # frame
    time.sleep(0.1)
