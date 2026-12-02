#!/usr/bin/env python3
"""Normalization of `sedonac -test <SoxTest|...>` transcripts, shared by run-oracle.sh
(which writes <Test>.out / <Test>.server.out from <Test>.raw.out) and
scripts/sedonac-gate.sh (which compares the Rust port's output with <Test>.raw.out).

A transcript interleaves two streams: the test's own output and the VM's stdout, which
the "ProcOut" thread copies with a "[s] " prefix.  How the two interleave is a race, so
they are compared separately:

client lines   every line that is not a "[s] " line, with
                 the scratch home path                       -> <home>
                 [N ms] / [Nms]       (all timings)          -> [<ms>]
                 "  DROPPING <seq> "  (DASP seq numbers start at a random value per
                                       session; the offsets are deterministic)
                                                             -> "  DROPPING +<offset> ",
                                       the offset (mod 2^16) from the first DROPPING seq
                                       after the last "[>] Connect" line (or the start)
                 "  DROPPING msgType=5 " (SoxTest drops one keep-alive per transfer;
                                       when it is sent depends on timing, so the line
                                       moves; only how many there are is deterministic)
                                                             -> removed, and counted
server lines   the "[s] " lines in order, with
                 buildDate: ...                              -> buildDate: <date>
               split into one block per VM run (a block starts at the "[s] " line before
               "[s] Sedona VM ...").  The last line of a block ("closed <id> (...)") can
               be missing: the test kills the VM right after closing its session, and the
               copy thread may not have read it yet.

A "[s] " line can also land in the middle of a client line (the client printed part of
a line, e.g. "-- sedonac.test.PstoreTest.test", then the copy thread a whole one): such
a line is split, the "[s] " part goes to the server lines and the client part is joined
with the next client line.

Command line: normalize_oracle.py client|server [HOME] < raw > normalized
"""
import io
import re
import sys

KEEPALIVE_DROP = "  DROPPING msgType=5 "
CLOSED = re.compile(r"^\[s\] -- MESSAGE \[sox::SoxService\] closed \S+ \(")


def read_lines(path):
    """the lines of a file, exactly (no newline translation: a stray '\\r' stays)"""
    with open(path, newline="") as f:
        text = f.read()
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    return lines


def split_streams(lines):
    """-> (client lines, server lines), repairing "[s] " lines printed mid-line"""
    client, server = [], []
    pending = ""  # a client line cut by a "[s] " line
    for l in lines:
        if pending:
            l = pending + l
            pending = ""
        if l.startswith("[s] "):
            server.append(l)
            continue
        i = l.find("[s] ")
        if i > 0 and i + 4 <= len(l):
            # only a VM line can follow "[s] " here: the client never prints "[s] "
            server.append(l[i:])
            pending = l[:i]
            continue
        client.append(l)
    if pending:
        client.append(pending)
    return client, server


def normalize_client(lines, home=None):
    """-> (normalized client lines without the keep-alive drops, number of those)"""
    res, keepalive_drops, base = [], 0, None
    for l in lines:
        if home:
            l = l.replace("/private" + home, "<home>").replace(home, "<home>")
        if l == KEEPALIVE_DROP:
            keepalive_drops += 1
            continue
        if l.startswith("[>] Connect"):
            base = None
        l = re.sub(r"\[[0-9]+ ?ms\]", "[<ms>]", l)
        m = re.match(r"^  DROPPING (-?[0-9]+) ", l)
        if m:
            seq = int(m.group(1))
            if base is None:
                base = seq
            l = "  DROPPING +%d " % ((seq - base) % 65536) + l[m.end():]
        res.append(l)
    return res, keepalive_drops


def normalize_server(lines):
    """-> the VM runs: a list of blocks of normalized "[s] " lines"""
    blocks = []
    for i, l in enumerate(lines):
        l = re.sub(r"^\[s\] buildDate: .*", "[s] buildDate: <date>", l)
        starts = l == "[s] " and i + 1 < len(lines) and lines[i + 1].startswith("[s] Sedona VM ")
        if starts or not blocks:
            blocks.append([])
        blocks[-1].append(l)
    return blocks


def same_vm_run(exp, act):
    """block equality, allowing either side to lack the final "closed" line"""
    if len(act) == len(exp) + 1 and CLOSED.match(act[-1]):
        act = act[:-1]
    elif len(exp) == len(act) + 1 and CLOSED.match(exp[-1]):
        exp = exp[:-1]
    return exp == act


if __name__ == "__main__":
    kind = sys.argv[1]
    home = sys.argv[2] if len(sys.argv) > 2 else None
    out = io.TextIOWrapper(sys.stdout.buffer, encoding="utf-8", newline="")
    raw = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8", newline="").read().split("\n")
    if raw and raw[-1] == "":
        raw.pop()
    client, server = split_streams(raw)
    if kind == "client":
        lines, n = normalize_client(client, home)
        for l in lines:
            out.write(l + "\n")
        out.write("#normalize: %d x %r removed\n" % (n, KEEPALIVE_DROP))
    else:
        for b in normalize_server(server):
            for l in b:
                out.write(l + "\n")
    out.flush()
