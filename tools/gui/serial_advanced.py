"""X11 observations shared by the native Serial advanced settings fixtures."""

from contextlib import suppress

from PIL import Image
from Xlib import X
from Xlib.error import BadDrawable, BadMatch, BadWindow


def capture_window(window):
    with suppress(BadWindow, BadDrawable, BadMatch):
        frame = window.get_geometry()
        raw = window.get_image(0, 0, frame.width, frame.height, X.ZPixmap, 0xFFFFFFFF)
        return Image.frombytes("RGB", (frame.width, frame.height), raw.data, "raw", "BGRX")
    return None


def find_popup(controls):
    for window in controls.root.query_tree().children:
        with suppress(BadWindow, BadDrawable):
            attrs = window.get_attributes()
            if not attrs.override_redirect or attrs.map_state != X.IsViewable:
                continue
            frame = window.get_geometry()
            if (frame.width, frame.height) == (175, 276):
                return window
    return None
