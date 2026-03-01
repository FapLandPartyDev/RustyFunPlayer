"""Validate matched screenshot geometry; visual judgment belongs to the reviewer."""

import math
import warnings
from io import BytesIO


def matched_image_size(reference, candidate, metadata):
    size = metadata.get("size")
    dpi = metadata.get("dpi")
    if (
        not isinstance(size, list)
        or len(size) != 2
        or any(type(value) is not int or value <= 0 for value in size)
        or type(dpi) not in (int, float)
        or not math.isfinite(dpi)
        or not 24 <= dpi <= 960
        or any(
            not isinstance(metadata.get(key), str) or not metadata[key].strip()
            for key in ("theme", "content")
        )
    ):
        return False
    try:
        from PIL import Image
    except ImportError as error:
        raise ValueError("UI evidence checks require tools/parity/requirements.txt") from error
    for path in (reference, candidate):
        data = path.read_bytes()
        try:
            with warnings.catch_warnings():
                warnings.simplefilter("error", Image.DecompressionBombWarning)
                with Image.open(BytesIO(data)) as image:
                    if (
                        image.format != "PNG"
                        or list(image.size) != size
                        or getattr(image, "is_animated", False)
                    ):
                        return False
                    image.verify()
                # verify checks container integrity; load also requires the
                # compressed pixels to decode successfully, from the same bytes.
                with Image.open(BytesIO(data)) as image:
                    image.load()
        except (
            OSError,
            SyntaxError,
            ValueError,
            Image.DecompressionBombError,
            Image.DecompressionBombWarning,
        ):
            return False
    return True
