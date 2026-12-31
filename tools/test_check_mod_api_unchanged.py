#!/usr/bin/env python3
"""Focused tests for the generated native-mod API comparison."""
import json
import unittest

from tools.check_mod_api_unchanged import internals_diff


CFG = 'feature = "upstream-parallel-mobs"'
PATH = "horizon_client::game::creatures::mob_group::Group::tick"


def catalog(*entries):
    return json.dumps({"internals": list(entries)})


def entry(*, cfg=None, signature="fn()", hash="same"):
    value = {"path": PATH, "kind": "method", "signature": signature, "hash": hash}
    if cfg is not None:
        value["cfg"] = cfg
    return value


class InternalsDiffTests(unittest.TestCase):
    def test_conditional_entry_preserved_unconditionally_is_not_removed(self):
        added, removed, changed = internals_diff(
            catalog(entry(cfg=CFG)),
            catalog(entry()),
        )

        self.assertEqual(added, [(PATH, "method", "")])
        self.assertEqual(removed, [])
        self.assertEqual(changed, [])

    def test_unconditional_signature_change_does_not_hide_removal(self):
        added, removed, changed = internals_diff(
            catalog(entry(cfg=CFG)),
            catalog(entry(signature="fn(u32)", hash="changed")),
        )

        self.assertEqual(added, [(PATH, "method", "")])
        self.assertEqual(removed, [(PATH, "method", CFG)])
        self.assertEqual(changed, [])

    def test_conditional_replacement_does_not_preserve_old_configuration(self):
        added, removed, changed = internals_diff(
            catalog(entry(cfg=CFG)),
            catalog(entry(cfg='feature = "other"')),
        )

        self.assertEqual(added, [(PATH, "method", 'feature = "other"')])
        self.assertEqual(removed, [(PATH, "method", CFG)])
        self.assertEqual(changed, [])


if __name__ == "__main__":
    unittest.main()
