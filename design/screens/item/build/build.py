#!/usr/bin/env python3
"""Builds design/screens/item/item.figcraft from design/pernix.figcraft. Run: python3 design/screens/item/build/build.py"""
import os
import sys

sys.dont_write_bytecode = True  # never write into design/build/, which belongs to the system

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import kit  # noqa: E402
import p3_detail  # noqa: E402
import p4_docs  # noqa: E402
import p5_threads  # noqa: E402
import p6_reports  # noqa: E402
import p8_assign  # noqa: E402
import p14_annotate  # noqa: E402

PAGES = [p3_detail, p4_docs, p5_threads, p6_reports, p8_assign, p14_annotate]

if __name__ == "__main__":
    kit.load_components()
    for p in PAGES:
        p.build_page()
    kit.build(os.path.join(kit.ITEM, "item.figcraft"))
