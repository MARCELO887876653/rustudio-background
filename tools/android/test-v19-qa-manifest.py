import runpy
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

DIR = Path(__file__).resolve().parent
mod = runpy.run_path(str(DIR / "prepare-v19-qa-manifest.py"))
attr = mod["attr"]
isolate = mod["isolate"]

class ManifestTest(unittest.TestCase):
    def test_isolation(self):
        root = isolate(ET.parse(DIR / "AndroidManifest.xml").getroot())
        self.assertEqual(root.get("package"), "io.github.rippelz.rustudio.v19qa")
        app = root.find("application")
        self.assertEqual(app.get(attr("allowBackup")), "false")
        self.assertEqual(app.get(attr("label")), "RuStudio V19 QA")
        self.assertEqual(app.find("activity").get(attr("name")), "io.github.rippelz.rustudio.RustudioActivity")
        self.assertEqual(app.find("service").get(attr("exported")), "false")
        self.assertEqual(len(app.find("activity").findall("intent-filter")), 1)
        self.assertNotIn("android.permission.REQUEST_INSTALL_PACKAGES",
            [e.get(attr("name")) for e in root.findall("uses-permission")])
    def test_unexpected_package_rejected(self):
        with self.assertRaises(ValueError):
            isolate(ET.fromstring('<manifest package="other"/>'))

if __name__ == "__main__":
    unittest.main()
