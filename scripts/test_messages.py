#!/usr/bin/env python3
"""Tests of scripts/messages.py."""

from __future__ import annotations

import unittest

from messages import convert


class Convert(unittest.TestCase):
    def converted(self, source: str, home: str = "axioval_ir") -> str:
        text, _ = convert(source, {"{at}: no message"}, home)
        # Nothing converted changes again.
        self.assertEqual(convert(text, {"{at}: no message"}, home)[0], text)
        return text

    def test_values_are_named_once_each(self) -> None:
        self.assertEqual(
            self.converted('let a = format!("{} is {x:.3} m, not {}", b.id(), c.local_id);'),
            'let a = message!("{id} is {x:.3} m, not {local_id}", id = b.id(), x, local_id = c.local_id);',
        )
        self.assertEqual(
            self.converted('format!("{0} and {0} {e:?}", one)'),
            'message!("{one} and {one} {e}", one, e = format!("{:?}", e))',
        )

    def test_nested_messages_writes_and_errors(self) -> None:
        self.assertEqual(
            self.converted('write!(f, "no {}", format!("{x} m", x = 1))'),
            'write!(f, "{}", message!("no {x}", x = message!("{x} m", x = 1)))',
        )
        self.assertEqual(
            self.converted('#[error("no {0} here")]\nA(String),'),
            '#[error("{}", message!("no {value} here", value = _0))]\nA(String),',
        )

    def test_lists_take_their_trait(self) -> None:
        self.assertEqual(
            self.converted('use a;\nlet b = c.join(", ") + &d.join(",");', "crate"),
            "use crate::wording::Listed as _;\nuse a;\n"
            'let b = c.listed(", ") + &d.join(",");',
        )

    def test_what_is_no_message_is_left(self) -> None:
        for source in (
            'format!("{a}/{b}")',
            'format!("{at}: no message")',
            '// format!("a {b}")',
            '#[cfg(test)]\nmod tests { fn a() { format!("a {b}") } }',
            'r#"format!("a {b}")"#',
        ):
            self.assertEqual(self.converted(source), source)
        # A field of a reference build ends before the next item.
        self.assertIn(
            "message!",
            self.converted('struct A { #[cfg(feature = "x")] a: B<C, D>, }\nfn b() { format!("a {b}") }'),
        )

    def test_a_width_from_a_value_is_left_and_told(self) -> None:
        text, told = convert('format!("{x:.places$} m wide")', set(), "axioval_ir")
        self.assertEqual(text, 'format!("{x:.places$} m wide")')
        self.assertIn("LEFT", told[0][1])


if __name__ == "__main__":
    unittest.main()
