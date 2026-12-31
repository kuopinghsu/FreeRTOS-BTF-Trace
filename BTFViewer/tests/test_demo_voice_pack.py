"""Uniform demo voice packs: install / export / normalize (package-mirror layout)."""
from __future__ import annotations

import importlib.util
import json
import os
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

BTF_ROOT = Path(__file__).resolve().parents[1]
if str(BTF_ROOT) not in sys.path:
    sys.path.insert(0, str(BTF_ROOT))

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from btf_viewer_pkg._bootstrap import install  # noqa: E402

install()

from btf_viewer_pkg import demo_inapp as dr  # noqa: E402

DEMO_DIR = BTF_ROOT / "demos" / "demo_8cores"
TEXT = DEMO_DIR / "attachments" / "text"
VOICE = DEMO_DIR / "demo" / "voice"


def _load_mod(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


dv = _load_mod("demo_voice", BTF_ROOT / "scripts" / "demo_voice.py")


class DemoVoicePackTests(unittest.TestCase):
    def test_shipped_demo_uses_lang_folders(self) -> None:
        self.assertTrue((TEXT / "en" / "01_title.txt").is_file())
        self.assertTrue((TEXT / "en" / "voice.json").is_file())
        self.assertTrue((VOICE / "en" / "01_title.mp3").is_file())
        self.assertTrue((VOICE / "en" / "voice.json").is_file())
        recs = {r["id"]: r for r in dv.iter_lang_records(DEMO_DIR)}
        self.assertIn("en", recs)
        self.assertIn("zh-tw", recs)
        self.assertNotIn("ja", recs)
        self.assertGreaterEqual(len(recs["en"]["scripts"]), 20)
        self.assertEqual(len(recs["zh-tw"]["scripts"]), len(recs["en"]["scripts"]))
        self.assertGreaterEqual(len(recs["en"]["clips"]), 20)
        data = json.loads((VOICE / "en" / "voice.json").read_text(encoding="utf-8"))
        self.assertEqual(data["schema"], "btf-demo-voice")
        self.assertEqual(data["id"], "en")

    def test_runner_resolves_voice_en_without_flat_files(self) -> None:
        clip = VOICE / "en" / "01_title.mp3"
        xml_dir = DEMO_DIR / "demo"
        got = dr.resolve_media_path(
            str(xml_dir / "voice" / "01_title.mp3"),
            {
                "XML_DIR": str(xml_dir),
                "CWD": str(DEMO_DIR),
                "BTF": str(DEMO_DIR),
                "REPO": str(DEMO_DIR),
                "LANG": "en",
                "VOICE_LANG": "en",
                "VOICE_DEFAULT": "en",
            },
        )
        self.assertEqual(got.resolve(), clip.resolve())

    def test_normalize_moves_flat_files(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            demo = Path(tmp)
            (demo / "attachments" / "text").mkdir(parents=True)
            (demo / "demo" / "voice").mkdir(parents=True)
            (demo / "attachments" / "text" / "01_title.txt").write_text("hello", encoding="utf-8")
            (demo / "demo" / "voice" / "01_title.mp3").write_bytes(b"en")
            stats = dv.normalize_demo(demo, "en")
            self.assertEqual(stats["moved"], 2)
            self.assertTrue((demo / "attachments" / "text" / "en" / "01_title.txt").is_file())
            self.assertTrue((demo / "demo" / "voice" / "en" / "01_title.mp3").is_file())
            self.assertFalse((demo / "attachments" / "text" / "01_title.txt").exists())
            self.assertFalse((demo / "demo" / "voice" / "01_title.mp3").exists())

    def test_script_path_means_the_demo_folder(self) -> None:
        script = DEMO_DIR / "demo" / "script.xml"
        self.assertEqual(dv.resolve_demo_dir(script), DEMO_DIR.resolve())
        self.assertEqual(dv.format_status(script), dv.format_status(DEMO_DIR))
        with tempfile.TemporaryDirectory() as tmp:
            flat = Path(tmp).resolve() / "my_demo.xml"
            flat.write_text("<demo/>", encoding="utf-8")
            self.assertEqual(dv.resolve_demo_dir(flat), flat.parent)

    def test_normalize_keeps_flat_files_that_differ(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            demo = Path(tmp)
            text = demo / "attachments" / "text"
            (text / "en").mkdir(parents=True)
            (text / "en" / "a.txt").write_text("OLD", encoding="utf-8")
            (text / "a.txt").write_text("NEW", encoding="utf-8")
            (text / "en" / "b.txt").write_text("same", encoding="utf-8")
            (text / "b.txt").write_text("same", encoding="utf-8")
            stats = dv.normalize_demo(demo, "en")
            self.assertEqual((stats["moved"], stats["skipped"]), (0, 2))
            self.assertEqual(stats["kept"], ["attachments/text/a.txt"])
            self.assertEqual((text / "a.txt").read_text(encoding="utf-8"), "NEW")
            self.assertEqual((text / "en" / "a.txt").read_text(encoding="utf-8"), "OLD")
            self.assertFalse((text / "b.txt").exists())
            stats = dv.normalize_demo(demo, "en", overwrite=True)
            self.assertEqual((stats["moved"], stats["kept"]), (1, []))
            self.assertEqual((text / "en" / "a.txt").read_text(encoding="utf-8"), "NEW")
            self.assertFalse((text / "a.txt").exists())

    def test_install_keeps_the_languages_of_a_pack_apart(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            pack = Path(tmp) / "pack"
            for lang in ("en", "ja"):
                for folder, name in (("text", "01.txt"), ("voice", "01.mp3"), ("voice-male", "01.mp3")):
                    (pack / folder / lang).mkdir(parents=True)
                    (pack / folder / lang / name).write_text(f"{folder} {lang}", encoding="utf-8")
                dv.write_manifest(pack / "voice" / lang / "voice.json", lang, f"Label {lang}")
            demo = Path(tmp) / "demo"
            demo.mkdir()
            info = dv.install_pack(demo, pack)
            self.assertEqual(info["langs"], ["en", "ja"])
            self.assertEqual(info["copied"], {"text": 2, "voice": 2})
            for lang in ("en", "ja"):
                clips = demo / "demo" / "voice" / lang
                script = demo / "attachments" / "text" / lang / "01.txt"
                self.assertEqual(script.read_text(encoding="utf-8"), f"text {lang}")
                self.assertEqual((clips / "01.mp3").read_text(encoding="utf-8"), f"voice {lang}")
                self.assertEqual(dv.read_manifest(clips / "voice.json")["label"], f"Label {lang}")

            only = Path(tmp) / "only"
            only.mkdir()
            info = dv.install_pack(only, pack, lang="ja")
            self.assertEqual(info["langs"], ["ja"])
            self.assertEqual([p.name for p in (only / "attachments" / "text").iterdir()], ["ja"])
            self.assertEqual(
                (only / "attachments" / "text" / "ja" / "01.txt").read_text(encoding="utf-8"), "text ja")
            with self.assertRaisesRegex(ValueError, "no files for de, only for en, ja"):
                dv.install_pack(only, pack, lang="de")

    def test_install_accepts_a_text_file_under_voice(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            pack = Path(tmp) / "pack"
            (pack / "voice" / "en").mkdir(parents=True)
            (pack / "voice" / "en" / "01.mp3").write_bytes(b"en")
            (pack / "voice" / "en" / "credits.txt").write_text("by me", encoding="utf-8")
            demo = Path(tmp) / "demo"
            demo.mkdir()
            info = dv.install_pack(demo, pack)
            self.assertEqual((info["lang"], info["copied"]), ("en", {"text": 1, "voice": 1}))

    def test_export_install_roundtrip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "src"
            dst = Path(tmp) / "dst"
            zip_path = Path(tmp) / "zh-tw.zip"
            (src / "attachments" / "text" / "zh-tw").mkdir(parents=True)
            (src / "demo" / "voice" / "zh-tw").mkdir(parents=True)
            (src / "attachments" / "text" / "zh-tw" / "01_title.txt").write_text("你好", encoding="utf-8")
            (src / "demo" / "voice" / "zh-tw" / "01_title.mp3").write_bytes(b"zh")
            dv.write_manifest(src / "demo" / "voice" / "zh-tw" / "voice.json", "zh-tw", "中文")
            out = dv.export_pack(src, "zh-tw", zip_path)
            self.assertTrue(out.is_file())
            with zipfile.ZipFile(out) as zf:
                names = set(zf.namelist())
            self.assertEqual(
                names,
                {"voice.json", "text/01_title.txt", "voice/01_title.mp3"},
            )
            (dst / "attachments" / "text" / "en").mkdir(parents=True)
            info = dv.install_pack(dst, out)
            self.assertEqual(info["lang"], "zh-tw")
            self.assertEqual(info["copied"]["text"], 1)
            self.assertEqual(info["copied"]["voice"], 1)
            self.assertEqual(
                (dst / "attachments" / "text" / "zh-tw" / "01_title.txt").read_text(encoding="utf-8"),
                "你好",
            )
            self.assertEqual((dst / "demo" / "voice" / "zh-tw" / "01_title.mp3").read_bytes(), b"zh")
            man = json.loads((dst / "demo" / "voice" / "zh-tw" / "voice.json").read_text(encoding="utf-8"))
            self.assertEqual(man["id"], "zh-tw")
            self.assertEqual(man["label"], "中文")

    def test_install_loose_files_with_lang_flag(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            demo = Path(tmp) / "demo"
            pack = Path(tmp) / "loose"
            demo.mkdir()
            pack.mkdir()
            (pack / "01_title.txt").write_text("Hallo", encoding="utf-8")
            (pack / "01_title.mp3").write_bytes(b"de")
            info = dv.install_pack(demo, pack, lang="de", label="Deutsch")
            self.assertEqual(info["lang"], "de")
            self.assertTrue((demo / "attachments" / "text" / "de" / "01_title.txt").is_file())
            self.assertTrue((demo / "demo" / "voice" / "de" / "01_title.mp3").is_file())

    def test_sync_xml_rewrites_languages(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            demo = Path(tmp)
            (demo / "attachments" / "text" / "en").mkdir(parents=True)
            (demo / "demo" / "voice" / "ja").mkdir(parents=True)
            (demo / "attachments" / "text" / "en" / "01.txt").write_text("hi", encoding="utf-8")
            (demo / "demo" / "voice" / "ja" / "01.mp3").write_bytes(b"ja")
            xml = demo / "demo" / "script.xml"
            xml.write_text(
                '<?xml version="1.0"?>\n<demo>\n  <meta>\n    <title>x</title>\n  </meta>\n</demo>\n',
                encoding="utf-8",
            )
            dv.sync_xml_languages(demo, "en")
            body = xml.read_text(encoding="utf-8")
            self.assertIn('<languages default="en">', body)
            self.assertIn('<language id="en" label="English"/>', body)
            self.assertIn('<language id="ja" label="日本語"/>', body)

    def test_rejects_zip_slip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            demo = Path(tmp) / "demo"
            demo.mkdir()
            zpath = Path(tmp) / "bad.zip"
            with zipfile.ZipFile(zpath, "w") as zf:
                zf.writestr("../escape.mp3", b"nope")
            with self.assertRaises(ValueError):
                dv.install_pack(demo, zpath, lang="en")


if __name__ == "__main__":
    unittest.main()
