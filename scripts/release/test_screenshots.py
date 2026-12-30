"""The store screenshots exist, are listed in the AppStream file and are big enough."""

from pathlib import Path
import struct
import unittest
import xml.etree.ElementTree as ET

from common import ROOT

FOLDER = ROOT / "packaging/screenshots"
METAINFO = ROOT / "packaging/linux/shotcraft.metainfo.xml"
ADDRESS = "https://raw.githubusercontent.com/alfu32/shotcraft/master/packaging/screenshots/"
SMALLEST = (1920, 1080)


def png_size(path: Path):
    head = path.read_bytes()[:24]
    if head[:8] != b"\x89PNG\r\n\x1a\n" or head[12:16] != b"IHDR":
        raise ValueError(f"{path.name} is not a PNG picture")
    return struct.unpack(">II", head[16:24])


class ScreenshotTests(unittest.TestCase):
    def test_every_screenshot_is_listed_and_at_least_full_hd(self):
        listed = []
        for image in ET.parse(METAINFO).getroot().iter("image"):
            address = image.text.strip()
            self.assertTrue(address.startswith(ADDRESS), address)
            path = FOLDER / address[len(ADDRESS):]
            size = png_size(path)
            self.assertGreaterEqual(size[0], SMALLEST[0], path.name)
            self.assertGreaterEqual(size[1], SMALLEST[1], path.name)
            self.assertEqual((int(image.get("width")), int(image.get("height"))), size, path.name)
            listed.append(path.name)
        self.assertEqual(sorted(listed), sorted(p.name for p in FOLDER.glob("*.png")))
        self.assertTrue(listed)


if __name__ == "__main__":
    unittest.main()
