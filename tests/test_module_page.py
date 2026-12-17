"""The Madula module settings page must speak the firmware's Rynk wire constants."""
import pathlib
import re
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
PAGE = (ROOT / "docs/module-select/index.html").read_text(encoding="utf-8")
MODULE = (ROOT / "vendor/rmk/src/madula_module.rs").read_text(encoding="utf-8")
RYNK = (ROOT / "vendor/rmk-types/src/protocol/rynk/mod.rs").read_text(encoding="utf-8")
ERRORS = (ROOT / "vendor/rmk-types/src/protocol/rynk/error.rs").read_text(encoding="utf-8")


def page_const(name):
    return re.search(rf"const {name} = ([^;]+);", PAGE).group(1).strip()


def rust_const(source, name):
    return re.search(rf"pub const {name}: \w+ = ([^;]+);", source).group(1).strip()


def uuid(value):
    hexed = rust_const(RYNK, value).removeprefix("0x").replace("_", "").lower()
    return f"{hexed[:8]}-{hexed[8:12]}-{hexed[12:16]}-{hexed[16:20]}-{hexed[20:]}"


class ModulePage(unittest.TestCase):
    def test_command_ids_match_firmware(self):
        for name in ["CMD_GET", "CMD_SET"]:
            self.assertEqual(int(page_const(name), 16), int(rust_const(MODULE, name), 16))

    def test_module_ids_match_firmware(self):
        ids = {int(i): n for i, n in re.findall(r'\{ id: (\d+), name: "([^"]+)"', PAGE)}
        firmware = [int(rust_const(MODULE, n)) for n in ["NONE", "TB", "LPPS", "IQS"]]
        self.assertEqual(sorted(ids), firmware)

    def test_transport_identifiers_match_rynk(self):
        triple = [int(v, 16) for v in re.findall(r"0x[0-9A-Fa-f]+", page_const("USB_CLASS"))]
        expected = [int(rust_const(RYNK, f"RYNK_USB_INTERFACE_{p}"), 16) for p in ["CLASS", "SUBCLASS", "PROTOCOL"]]
        self.assertEqual(triple, expected)
        for page, rust in [("SERVICE_UUID", "RYNK_SERVICE_UUID"), ("INPUT_CHAR_UUID", "RYNK_INPUT_CHAR_UUID"),
                           ("OUTPUT_CHAR_UUID", "RYNK_OUTPUT_CHAR_UUID")]:
            self.assertEqual(page_const(page).strip('"'), uuid(rust))
        self.assertEqual(int(page_const("BLE_CHUNK")), int(rust_const(RYNK, "RYNK_BLE_CHUNK_SIZE")))

    def test_error_names_follow_variant_order(self):
        body = re.search(r"pub enum RynkError \{(.*?)\n\}", ERRORS, re.S).group(1)
        variants = re.findall(r"^\s+([A-Z]\w+),", body, re.M)
        self.assertEqual(variants[:9], ["Malformed", "NotReady", "StorageFault", "Internal", "Unimplemented",
                                        "Invalid", "UnknownCmd", "Locked", "Busy"])
        self.assertEqual(len(re.findall(r'"[^"]+"', page_const("ERRORS"))), 9)


if __name__ == "__main__":
    unittest.main()
