import json, tempfile, unittest, zipfile
from pathlib import Path
from package_server_update import package

class ServerUpdateTests(unittest.TestCase):
    def test_package_contains_core_only_and_preserves_executable_bits(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);source=root/"source";source.mkdir()
            for name in ["amp-cast","amp-server-update","amp-prepare","LICENSE","THIRD_PARTY_NOTICES.md"]:(source/name).write_bytes(b"binary")
            (source/"build.json").write_text(json.dumps({"source_sha":"a"*40}))
            (source/"server.json").write_bytes(b"private-settings")
            (source/"manager").mkdir();(source/"manager/private.txt").write_bytes(b"private")
            archive=root/"server.zip";names=package(source,archive)
            with zipfile.ZipFile(archive) as zipped:
                self.assertEqual(set(names),set(zipped.namelist()))
                self.assertNotIn("server.json",names)
                self.assertEqual((zipped.getinfo("amp-server-update").external_attr>>16)&0o777,0o755)
    def test_missing_helper_rejects_package(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);(root/"build.json").write_text(json.dumps({"source_sha":"a"*40}));(root/"amp-cast.exe").write_bytes(b"app")
            with self.assertRaisesRegex(ValueError,"Incomplete server update"):
                package(root,root/"update.zip")
            self.assertFalse((root/"update.zip").exists())

class WindowsServerUpdateTests(unittest.TestCase):
    def windows_source(self, root):
        source=root/"source";source.mkdir()
        for name in ["amp-cast.exe","amp-server-update.exe","amp-prepare.exe","LICENSE","THIRD_PARTY_NOTICES.md"]:(source/name).write_bytes(b"binary")
        (source/"build.json").write_text(json.dumps({"source_sha":"b"*40}))
        (source/"server.json").write_bytes(b"private-settings")
        return source
    def test_windows_package_brings_the_launcher_and_tray(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);source=self.windows_source(root)
            manager=root/"manager";(manager/"runtimes").mkdir(parents=True)
            (manager/"amp-server-manager.exe").write_bytes(b"tray");(manager/"runtimes/x.dll").write_bytes(b"dll")
            (manager/"build.json").write_text("stale")
            archive=root/"server.zip";names=package(source,archive,manager)
            with zipfile.ZipFile(archive) as zipped:
                listed=set(zipped.namelist())
                self.assertEqual(set(names),listed)
                for name in ["launch-windows-installed.ps1","Start AMP Verse Server.ps1","Server Tray.cmd","Open AMP Verse Server.cmd","Run Server Console.cmd","manager/amp-server-manager.exe","manager/runtimes/x.dll","manager/build.json"]:
                    self.assertIn(name,listed)
                self.assertNotIn("server.json",listed)
                record=json.loads(zipped.read("manager/build.json"))
                self.assertEqual(record["source_commit"],"b"*40)
                self.assertEqual({f["path"] for f in record["files"]},{"amp-server-manager.exe","runtimes/x.dll"})
                self.assertIn(b"-Mode Tray",zipped.read("Server Tray.cmd"))
    def test_core_only_windows_package_stays_acceptable_to_older_servers(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);source=self.windows_source(root)
            names=package(source,root/"server.zip")
            self.assertEqual(set(names),{"amp-cast.exe","amp-server-update.exe","amp-prepare.exe","build.json","LICENSE","THIRD_PARTY_NOTICES.md"})
