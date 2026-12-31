"""The Makefiles rebuild what a changed setting or header affects."""
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parent.parent
FAKE_GCC = """#!/bin/sh
echo "$@" >> "$COMPILER_LOG"
while [ $# -gt 0 ]; do
    [ "$1" = -o ] && echo object > "$2"
    shift
done
"""


@unittest.skipIf(os.name == "nt" or not shutil.which("make"), "needs make and a POSIX shell")
class MakefileTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.temp = Path(folder.name)

    def make(self, *arguments, **environment):
        # Settings of a make that runs these tests must not get into the one under test.
        clean = {name: value for name, value in os.environ.items() if name not in ("MAKEFLAGS", "MFLAGS", "MAKELEVEL")}
        return subprocess.run(["make", *arguments], env=dict(clean, **environment), check=True,
                              stdout=subprocess.PIPE, universal_newlines=True).stdout

    def test_demo_is_rebuilt_for_another_max_trace_events(self):
        compiler, log, objects = self.temp / "fake-gcc", self.temp / "log", self.temp / "obj"
        compiler.write_text(FAKE_GCC)
        compiler.chmod(0o755)
        names = ["stress_128/main.o", "freertos_test/main.o", "freertos/btf_trace.o", "freertos/port.o"]

        def compiled(*settings):
            log.write_text("")
            self.make("-C", str(ROOT / "Demo/examples"), "RISCV_PREFIX=%s/fake-" % self.temp, "CORES=128",
                      "OBJDIR=%s" % objects, "OUTDIR=%s/out" % self.temp, *settings,
                      *(str(objects / name) for name in names), COMPILER_LOG=str(log))
            # Some file systems store whole seconds only.
            for path in objects.rglob("*"):
                if path.is_file():
                    os.utime(str(path), (path.stat().st_atime, path.stat().st_mtime - 10))
            return log.read_text().splitlines()

        self.assertEqual(len(compiled()), len(names))
        self.assertEqual(compiled(), [])
        commands = compiled("MAX_TRACE_EVENTS=160000")
        self.assertEqual(len(commands), len(names))
        for command in commands:
            self.assertIn("-DconfigMAX_TRACE_EVENTS=160000", command)
        self.assertEqual(compiled("MAX_TRACE_EVENTS=160000"), [])

    def test_gentrace_is_rebuilt_for_a_new_trace_header(self):
        build = self.temp / "tools"
        build.mkdir()
        for name in ("gentrace.o", "gentrace"):
            (build / name).write_text("")
        header = "../FreeRTOS-Trace/btf_trace.h"
        self.assertNotIn("gentrace.c", self.make("-n", "-C", str(ROOT / "tools"), "BUILD_DIR=%s" % build))
        self.assertIn("gentrace.c", self.make("-n", "-C", str(ROOT / "tools"), "BUILD_DIR=%s" % build, "-W", header))


if __name__ == "__main__":
    unittest.main()
